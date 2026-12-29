//! A source is chosen locally on the host. Never substitute another screen if it
//! disappears: the replacement may contain information the user did not share.
use std::{
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

mod encode;
mod monitors;
#[cfg(target_os = "linux")]
mod output;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(target_os = "linux")]
mod wayland;

#[derive(Debug, Clone)]
pub struct Config {
    pub source: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub quality: u8,
}

#[derive(Debug, PartialEq, Eq, Clone, serde::Serialize)]
pub struct Source {
    pub id: String,
    pub label: String,
}

pub fn sources() -> Vec<Source> {
    let mut list = monitors::sources();
    list.push(Source {
        id: "demo".into(),
        label: "Patrón de prueba".into(),
    });
    list
}

fn command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Blocks until the caller signals cancellation or the selected output ends.
/// The callback receives complete, independent, full-range JPEG frames.
pub fn run(
    cfg: Config,
    stop: Arc<AtomicBool>,
    on_frame: impl FnMut(Vec<u8>),
) -> Result<(), String> {
    if !(64..=8192).contains(&cfg.width)
        || !(64..=8192).contains(&cfg.height)
        || cfg.width * cfg.height > 17_000_000
        || !(1..=240).contains(&cfg.fps)
        || !(1..=100).contains(&cfg.quality)
    {
        return Err("Revisa el tamaño, la frecuencia y la calidad de la imagen.".into());
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut cmd = encode::ffmpeg();
    if cfg.source == "demo" {
        cmd.args(["-re", "-f", "lavfi", "-i"]).arg(format!(
            "testsrc2=size={}x{}:rate={}",
            cfg.width, cfg.height, cfg.fps
        ));
    } else {
        #[cfg(target_os = "linux")]
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            if matches!(cfg.source.as_str(), "portal" | "portal-window")
                || cfg.source == "extend" && !output::available()
            {
                return portal::capture(&cfg, &stop, on_frame);
            }
            if cfg.source == "extend" {
                let output = output::create(&cfg)?;
                return wayland::capture(&cfg, &output.name, &stop, on_frame);
            }
            return wayland::capture(&cfg, monitors::selected(&cfg)?, &stop, on_frame);
        }
        let screen = monitors::input(&mut cmd, &cfg)?;
        return encode::stream(cmd, &cfg, "", &stop, |_, done| screen.watch(done), on_frame);
    }
    encode::stream(cmd, &cfg, "", &stop, |_, _| Ok(()), on_frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_settings_are_rejected_before_startup() {
        let cfg = Config {
            source: "demo".into(),
            width: u32::MAX,
            height: 1080,
            fps: 60,
            quality: 85,
        };
        assert!(run(cfg, Arc::new(AtomicBool::new(false)), |_| unreachable!()).is_err());
    }

    #[test]
    #[ignore = "requires ffmpeg with lavfi and mjpeg"]
    fn captures_and_stops_synthetic_animation() {
        let cfg = Config {
            source: "demo".into(),
            width: 640,
            height: 360,
            fps: 60,
            quality: 90,
        };
        let stop = Arc::new(AtomicBool::new(false));
        let mut frames = vec![];
        run(cfg, stop.clone(), |frame| {
            frames.push(frame);
            if frames.len() == 3 {
                stop.store(true, Ordering::Release);
            }
        })
        .unwrap();
        assert_eq!(frames.len(), 3);
        assert_ne!(frames[0], frames[2]);
        for frame in frames {
            assert!(frame.starts_with(&[0xff, 0xd8]));
            assert!(frame.ends_with(&[0xff, 0xd9]));
        }
    }
}
