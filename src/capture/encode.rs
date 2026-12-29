use super::{command, Config};
use std::{
    io::{self, BufRead, BufReader, Read},
    process::{Child, ChildStdin, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

pub(super) fn ffmpeg() -> Command {
    let mut cmd = command("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-filter_threads",
        "4",
    ]);
    cmd
}

pub(super) fn stream(
    mut cmd: Command,
    cfg: &Config,
    orientation: &str,
    stop: &AtomicBool,
    feed: impl FnOnce(ChildStdin, &AtomicBool) -> Result<(), String> + Send,
    on_frame: impl FnMut(Vec<u8>),
) -> Result<(), String> {
    // Full-resolution chroma keeps colored edges and small type legible.
    // Preserve aspect ratio, never upscale and leave letterboxing to the client.
    let filter = format!(
        "{orientation}scale=w='min(iw,{})':h='min(ih,{})':force_original_aspect_ratio=decrease:force_divisible_by=2:flags=bicubic:out_range=full:out_color_matrix=bt601,format=yuvj444p",
        cfg.width, cfg.height
    );
    let q = 2 + (100 - cfg.quality) as u32 * 16 / 100;
    let mut child = cmd
        .args(["-an", "-vf", &filter, "-c:v", "mjpeg", "-threads", "4"])
        .args([
            "-thread_type",
            "slice",
            "-huffman",
            "default",
            "-q:v",
            &q.to_string(),
        ])
        .args([
            "-fps_mode",
            "passthrough",
            "-flush_packets",
            "1",
            "-f",
            "mpjpeg",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar FFmpeg. Verifica que esté en PATH. {e}"))?;
    let input = child.stdin.take().unwrap();
    consume(child, "FFmpeg", stop, |done| feed(input, done), on_frame)
}

pub(super) fn consume(
    mut child: Child,
    name: &str,
    stop: &AtomicBool,
    feed: impl FnOnce(&AtomicBool) -> Result<(), String> + Send,
    mut on_frame: impl FnMut(Vec<u8>),
) -> Result<(), String> {
    let mut frames = BufReader::new(child.stdout.take().unwrap());
    let mut errors = child.stderr.take().unwrap();
    let done = AtomicBool::new(false);
    thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let result = feed(&done);
            if result.is_err() {
                done.store(true, Ordering::Release);
            }
            result
        });
        let stderr = scope.spawn(|| {
            let mut bytes = vec![];
            let _ = errors.by_ref().take(4096).read_to_end(&mut bytes);
            let _ = io::copy(&mut errors, &mut io::sink());
            String::from_utf8_lossy(&bytes).trim().to_owned()
        });
        // Closing the encoder interrupts both blocking pipe operations even when
        // the Wayland desktop is idle. Also reap it if the callback unwinds.
        scope.spawn(|| {
            while !done.load(Ordering::Acquire) && !stop.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(20));
            }
            done.store(true, Ordering::Release);
            let _ = child.kill();
            let _ = child.wait();
        });
        struct Finish<'a>(&'a AtomicBool);
        impl Drop for Finish<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let finish = Finish(&done);
        let result = loop {
            if stop.load(Ordering::Relaxed) {
                break Ok(());
            }
            match next_frame(&mut frames) {
                Ok(frame) if !stop.load(Ordering::Relaxed) && !done.load(Ordering::Acquire) => {
                    on_frame(frame)
                }
                Ok(_) => break Ok(()),
                Err(e) => break Err(format!("Se interrumpió la captura. {e}")),
            }
        };
        drop(finish);
        let sent = writer.join().map_err(|_| "Falló la captura de pantalla.")?;
        let error = stderr.join().unwrap_or_default();
        if stop.load(Ordering::Relaxed) {
            Ok(())
        } else if !error.is_empty() {
            Err(format!(
                "{name} · {}",
                error.chars().take(350).collect::<String>()
            ))
        } else {
            sent.and(result)
        }
    })
}

// The encoders' multipart framing is length-delimited. Looking for 0xFFD9 in the
// byte stream instead could truncate a frame in a JPEG metadata segment.
fn next_frame(reader: &mut impl BufRead) -> io::Result<Vec<u8>> {
    use io::ErrorKind::InvalidData;
    let mut line = String::new();
    let mut length = None;
    for _ in 0..8 {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<usize>().ok();
            }
        } else if line.trim().is_empty() && length.is_some() {
            break;
        }
    }
    let size = length
        .filter(|n| (4..=64 * 1024 * 1024).contains(n))
        .ok_or(InvalidData)?;
    let mut bytes = vec![0u8; size];
    reader.read_exact(&mut bytes)?;
    if !bytes.starts_with(&[0xff, 0xd8]) || !bytes.ends_with(&[0xff, 0xd9]) {
        return Err(InvalidData.into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipart_handles_metadata_and_adjacent_frames() {
        let jpeg = b"\xff\xd8\xff\xd9\0\0\xff\xd9";
        let part = [
            b"\r\n--ffmpeg\r\nContent-length: 8\r\n\r\n".as_slice(),
            jpeg,
        ]
        .concat();
        let bytes = part.repeat(2);
        let mut stream = BufReader::with_capacity(3, bytes.as_slice());
        assert_eq!(next_frame(&mut stream).unwrap(), jpeg);
        assert_eq!(next_frame(&mut stream).unwrap(), jpeg);
        assert!(next_frame(&mut stream).is_err());
    }

    #[test]
    fn rejects_bad_lengths_before_allocation() {
        let mut stream = b"Content-Length: 999999999\r\n\r\n".as_slice();
        assert_eq!(
            next_frame(&mut stream).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    #[ignore = "requires ffmpeg"]
    fn rgb_primary_colors_and_range_survive_jpeg_round_trip() {
        use std::io::Write;
        let cfg = Config {
            source: "demo".into(),
            width: 128,
            height: 96,
            fps: 60,
            quality: 90,
        };
        let colors = [
            [0u8, 0, 0],
            [255, 255, 255],
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
        ];
        let mut cmd = ffmpeg();
        cmd.args([
            "-f",
            "rawvideo",
            "-pixel_format",
            "bgr0",
            "-video_size",
            "128x96",
            "-framerate",
            "60",
            "-i",
            "pipe:0",
        ]);
        let stop = AtomicBool::new(false);
        let mut frames = vec![];
        stream(
            cmd,
            &cfg,
            "",
            &stop,
            |mut input, _| {
                for [r, g, b] in colors {
                    input.write_all(&[b, g, r, 0].repeat(128 * 96)).unwrap();
                }
                Ok(())
            },
            |frame| {
                frames.push(frame);
                if frames.len() == colors.len() {
                    stop.store(true, Ordering::Release);
                }
            },
        )
        .unwrap();
        let mut decoder = ffmpeg()
            .args([
                "-f",
                "mjpeg",
                "-i",
                "pipe:0",
                "-vf",
                "scale=1:1",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        decoder
            .stdin
            .take()
            .unwrap()
            .write_all(&frames.concat())
            .unwrap();
        let pixels = decoder.wait_with_output().unwrap().stdout;
        assert_eq!(pixels.len(), colors.len() * 3);
        for (channel, expected) in pixels.iter().zip(colors.concat()) {
            assert!(
                channel.abs_diff(expected) <= 3,
                "RGB drift: {channel} vs {expected}"
            );
        }
    }
}
