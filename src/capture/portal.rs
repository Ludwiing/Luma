//! A portal grants access to one PipeWire source for one session. Never replace
//! a selected window or virtual output with a physical monitor.
use super::{command, encode, Config, Source};
use ashpd::desktop::{
    screencast::{CursorMode, Screencast, SourceType},
    PersistMode, Session,
};
use ashpd::enumflags2::BitFlags;
use async_io::{block_on, Timer};
use futures_lite::future::or;
use std::{
    os::fd::OwnedFd,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const WINDOW: &str = "portal-window";

fn choices(types: BitFlags<SourceType>, niri: bool) -> Vec<Source> {
    let mut list = vec![];
    // The GNOME portal advertises Virtual even when niri only implements
    // RecordWindow and RecordMonitor. Keep real virtual outputs separate.
    if !niri && types.contains(SourceType::Virtual) {
        list.push(Source {
            id: "extend".into(),
            label: "Extender escritorio".into(),
        });
    }
    if niri && types.contains(SourceType::Window) {
        list.push(Source {
            id: WINDOW.into(),
            label: "Compartir una ventana".into(),
        });
    }
    if types.contains(SourceType::Monitor) {
        list.push(Source {
            id: "portal".into(),
            label: "Elegir pantalla del sistema".into(),
        });
    }
    list
}

pub(super) fn sources() -> Vec<Source> {
    block_on(or(
        async {
            let Ok(proxy) = Screencast::new().await else {
                return vec![];
            };
            let Ok(types) = proxy.available_source_types().await else {
                return vec![];
            };
            choices(types, std::env::var_os("NIRI_SOCKET").is_some())
        },
        async {
            Timer::after(Duration::from_millis(1200)).await;
            vec![]
        },
    ))
}

fn error(err: ashpd::Error) -> String {
    format!("El portal del escritorio no autorizó la captura. {err}")
}

type Cast = Session<'static, Screencast<'static>>;

fn source_type(id: &str) -> Result<SourceType, String> {
    match id {
        WINDOW => Ok(SourceType::Window),
        "extend" => Ok(SourceType::Virtual),
        "portal" => Ok(SourceType::Monitor),
        _ => Err("El origen de captura no es válido.".into()),
    }
}

fn verify_stream(kind: SourceType, actual: Option<SourceType>) -> Result<(), String> {
    if kind == SourceType::Window && actual != Some(SourceType::Window) {
        return Err("El sistema no confirmó que se comparte una sola ventana.".into());
    }
    if actual.is_some_and(|actual| actual != kind) {
        return Err("El tipo de pantalla del portal no coincide con el elegido.".into());
    }
    Ok(())
}

async fn authorize(
    portal: &Screencast<'static>,
    session: &Cast,
    kind: SourceType,
) -> Result<(OwnedFd, u32), String> {
    let modes = portal.available_cursor_modes().await.map_err(error)?;
    let cursor = if modes.contains(CursorMode::Embedded) {
        CursorMode::Embedded
    } else {
        CursorMode::Hidden
    };
    portal
        .select_sources(
            session,
            cursor,
            kind.into(),
            false,
            None,
            PersistMode::DoNot,
        )
        .await
        .map_err(error)?
        .response()
        .map_err(error)?;
    let response = portal
        .start(session, None)
        .await
        .map_err(error)?
        .response()
        .map_err(error)?;
    let [stream] = response.streams() else {
        return Err("Selecciona un solo origen para compartir.".into());
    };
    verify_stream(kind, stream.source_type())?;
    let remote = portal.open_pipe_wire_remote(session).await.map_err(error)?;
    Ok((remote, stream.pipe_wire_node_id()))
}

fn pipeline(cmd: &mut Command, cfg: &Config) {
    // Colorimetry 1:4:7:1 is full-range YCbCr with a BT.601 matrix,
    // sRGB transfer and BT.709 primaries, matching desktop JPEG decoders.
    let geometry = format!("width={},height={}", cfg.width, cfg.height);
    if cfg.source == "extend" {
        // Mutter negotiates a virtual output's size through PipeWire caps.
        cmd.arg("!").arg(format!(
            "video/x-raw,{geometry},max-framerate={}/1",
            cfg.fps
        ));
    }
    cmd.args([
        "!",
        "queue",
        "leaky=downstream",
        "max-size-buffers=1",
        "!",
        "videorate",
        "drop-only=true",
    ])
    .arg(format!("max-rate={}", cfg.fps));
    if cfg.source == WINDOW {
        // Niri exports DMA-BUFs with a mandatory DRM modifier. Let EGL
        // negotiate and import them before the CPU scaler accesses pixels.
        cmd.env("GST_GL_WINDOW", "wayland")
            .env("GST_GL_PLATFORM", "egl")
            .args([
                "!",
                "glupload",
                "!",
                "glcolorconvert",
                "!",
                "video/x-raw(memory:GLMemory),format=RGBA",
                "!",
                "gldownload",
                "!",
                "video/x-raw,format=RGBA",
            ]);
    }
    cmd.args([
        "!",
        "videoconvertscale",
        "add-borders=true",
        "n-threads=4",
        "!",
    ])
    .arg(format!(
        "video/x-raw,{geometry},pixel-aspect-ratio=1/1,format=Y444,colorimetry=1:4:7:1"
    ))
    .args(["!", "jpegenc"])
    .arg(format!("quality={}", cfg.quality))
    .args(["!", "multipartmux", "!", "fdsink", "fd=1", "sync=false"]);
}

pub(super) fn capture(
    cfg: &Config,
    stop: &AtomicBool,
    on_frame: impl FnMut(Vec<u8>),
) -> Result<(), String> {
    // Follow the selected window's PipeWire node across workspace changes.
    // Never substitute a crop of the visible monitor.
    let kind = source_type(&cfg.source)?;
    let (portal, session) = block_on(or(
        async {
            let portal = Screencast::new().await.map_err(error)?;
            let session = portal.create_session().await.map_err(error)?;
            Ok((portal, session))
        },
        async {
            Timer::after(Duration::from_secs(4)).await;
            Err("El portal del escritorio no responde.".to_string())
        },
    ))?;
    let selection = block_on(or(authorize(&portal, &session, kind), async {
        while !stop.load(Ordering::Relaxed) {
            Timer::after(Duration::from_millis(75)).await;
        }
        Err("Cancelado.".into())
    }));
    let result = selection.and_then(|(remote, node)| {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        // stdin is the portal's restricted remote, copied only into this
        // process. Do not clear CLOEXEC in our multithreaded host.
        let mut cmd = command("gst-launch-1.0");
        cmd.args(["-q", "pipewiresrc", "fd=0"])
            .arg(format!("path={node}"));
        pipeline(&mut cmd, cfg);
        let child = cmd
            .stdin(Stdio::from(remote))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Falta GStreamer con el complemento de PipeWire. {e}"))?;
        encode::consume(child, "GStreamer", stop, |_| Ok(()), on_frame)
    });
    block_on(or(
        async {
            let _ = session.close().await;
        },
        async {
            Timer::after(Duration::from_secs(1)).await;
        },
    ));
    result
}

#[cfg(test)]
#[test]
fn niri_window_selection_is_capability_gated_and_never_falls_back() {
    use SourceType::{Monitor, Virtual, Window};
    let list = choices(Monitor | Virtual | Window, true);
    let ids = list.iter().map(|s| s.id.as_str()).collect::<Vec<_>>();
    assert_eq!(ids, [WINDOW, "portal"]);
    assert!(choices(Monitor.into(), true).iter().all(|s| s.id != WINDOW));
    assert_eq!(choices(Virtual.into(), false)[0].id, "extend");
    assert_eq!(source_type(WINDOW).unwrap(), Window);
    assert!(source_type("missing").is_err());
    assert!(verify_stream(Window, Some(Window)).is_ok());
    for actual in [None, Some(Monitor), Some(Virtual)] {
        assert!(verify_stream(Window, actual).is_err());
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires gst-launch-1.0 and gst-plugins-good"]
fn pipeline_delivers_multipart_jpegs() {
    synthetic_pipeline("extend");
}

#[cfg(test)]
#[test]
#[ignore = "requires GStreamer GL and an EGL Wayland display"]
fn window_pipeline_converts_portrait_to_letterboxed_jpegs() {
    synthetic_pipeline(WINDOW);
}

#[cfg(test)]
fn synthetic_pipeline(source: &str) {
    let cfg = Config {
        source: source.into(),
        width: 800,
        height: 600,
        fps: 60,
        quality: 90,
    };
    let mut cmd = command("gst-launch-1.0");
    cmd.args(["-q", "videotestsrc", "is-live=true", "num-buffers=20"]);
    if source == WINDOW {
        cmd.args(["!", "video/x-raw,width=690,height=1020,format=BGRx"]);
    }
    pipeline(&mut cmd, &cfg);
    let child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stop = AtomicBool::new(false);
    let mut count = 0;
    encode::consume(
        child,
        "GStreamer",
        &stop,
        |_| Ok(()),
        |frame| {
            assert!(frame.starts_with(&[255, 216]));
            let sof = frame
                .windows(2)
                .position(|marker| marker == [255, 192])
                .unwrap();
            assert_eq!(&frame[sof + 5..sof + 7], &(cfg.height as u16).to_be_bytes());
            assert_eq!(&frame[sof + 7..sof + 9], &(cfg.width as u16).to_be_bytes());
            count += 1;
            if count >= 2 {
                stop.store(true, Ordering::Release);
            }
        },
    )
    .unwrap();
    assert_eq!(count, 2);
}
