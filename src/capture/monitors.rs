//! Enumerate only active screens, then resolve the selected ID again at start.
use super::{Config, Source};
use std::{
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

#[derive(Debug, PartialEq)]
pub(super) struct Monitor {
    id: String,
    label: String,
    width: u32,
    height: u32,
    #[cfg(not(target_os = "macos"))]
    x: i32,
    #[cfg(not(target_os = "macos"))]
    y: i32,
    #[cfg(target_os = "macos")]
    index: u32,
}

pub(super) fn selected(cfg: &Config) -> Result<&str, String> {
    cfg.source
        .strip_prefix("monitor:")
        .ok_or_else(|| "Selecciona una pantalla disponible.".into())
}

pub(super) fn sources() -> Vec<Source> {
    #[cfg(target_os = "linux")]
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        let Ok(mut list) = super::wayland::sources() else {
            return super::portal::sources();
        };
        if !list.is_empty() && super::output::available() {
            list.insert(
                0,
                Source {
                    id: "extend".into(),
                    label: "Extender escritorio".into(),
                },
            );
        }
        if std::env::var_os("NIRI_SOCKET").is_some() {
            list.extend(
                super::portal::sources()
                    .into_iter()
                    .filter(|s| s.id == "portal-window"),
            );
        }
        return list;
    }
    active()
        .into_iter()
        .map(|m| Source {
            id: format!("monitor:{}", m.id),
            label: format!("Pantalla {} · {}×{}", m.label, m.width, m.height),
        })
        .collect()
}

pub(super) fn input(cmd: &mut Command, cfg: &Config) -> Result<Monitor, String> {
    let id = selected(cfg)?;
    let screen = active()
        .into_iter()
        .find(|m| m.id == id)
        .ok_or("La pantalla elegida ya no está activa. Vuelve a seleccionarla.")?;
    let fps = cfg.fps.to_string();
    #[cfg(target_os = "linux")]
    {
        let display = std::env::var("DISPLAY").map_err(|_| "No se encontró la sesión X11.")?;
        cmd.args(["-f", "x11grab", "-draw_mouse", "1", "-framerate", &fps])
            .arg("-video_size")
            .arg(format!("{}x{}", screen.width, screen.height))
            .arg("-i")
            .arg(format!("{display}+{},{}", screen.x, screen.y));
    }
    #[cfg(windows)]
    cmd.args(["-f", "gdigrab", "-draw_mouse", "1", "-framerate", &fps])
        .arg("-offset_x")
        .arg(screen.x.to_string())
        .arg("-offset_y")
        .arg(screen.y.to_string())
        .arg("-video_size")
        .arg(format!("{}x{}", screen.width, screen.height))
        .args(["-i", "desktop"]);
    #[cfg(target_os = "macos")]
    // Name the screen explicitly. Numeric AVFoundation device indices move
    // when a camera is attached and could unexpectedly select a webcam.
    cmd.args([
        "-f",
        "avfoundation",
        "-capture_cursor",
        "1",
        "-framerate",
        &fps,
    ])
    .arg("-i")
    .arg(format!("Capture screen {}:none", screen.index));
    Ok(screen)
}

impl Monitor {
    // gdigrab and x11grab refer to a rectangle in the desktop. End the
    // stream if it no longer belongs to the selected, unchanged display.
    pub(super) fn watch(&self, stop: &AtomicBool) -> Result<(), String> {
        loop {
            if !active().contains(self) {
                return Err("Cambió la configuración de pantallas. Vuelve a conectar.".into());
            }
            for _ in 0..6 {
                if stop.load(Ordering::Acquire) {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(40));
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn active() -> Vec<Monitor> {
    let Ok(r) = super::command("xrandr")
        .arg("--listactivemonitors")
        .output()
    else {
        return vec![];
    };
    String::from_utf8_lossy(&r.stdout)
        .lines()
        .filter_map(xrandr_line)
        .collect()
}

#[cfg(target_os = "linux")]
fn xrandr_line(line: &str) -> Option<Monitor> {
    let mut parts = line.split_whitespace().skip(1);
    let id = parts.next()?.trim_start_matches(['+', '*']);
    let mut geometry = parts.next()?.split('+');
    let (width, height) = geometry.next()?.split_once('x')?;
    let pixels = |s: &str| s.split('/').next()?.parse::<u32>().ok().filter(|n| *n > 0);
    Some(Monitor {
        id: id.into(),
        label: id.into(),
        width: pixels(width)?,
        height: pixels(height)?,
        x: geometry.next()?.parse().ok()?,
        y: geometry.next()?.parse().ok()?,
    })
}

#[cfg(target_os = "macos")]
fn active() -> Vec<Monitor> {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetActiveDisplayList(n: u32, displays: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayPixelsWide(display: u32) -> usize;
        fn CGDisplayPixelsHigh(display: u32) -> usize;
    }
    let mut ids = [0u32; 64];
    let mut count = 0;
    // SAFETY: CoreGraphics writes at most ids.len() CGDirectDisplayIDs. It
    // uses the same active-display order as FFmpeg's screen-name lookup.
    unsafe {
        if CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) != 0 {
            return vec![];
        }
        ids.into_iter()
            .take(count as usize)
            .enumerate()
            .map(|(i, id)| Monitor {
                id: id.to_string(),
                label: (i + 1).to_string(),
                index: i as u32,
                width: CGDisplayPixelsWide(id) as u32,
                height: CGDisplayPixelsHigh(id) as u32,
            })
            .collect()
    }
}

#[cfg(windows)]
fn active() -> Vec<Monitor> {
    #[repr(C)]
    #[derive(Default)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct MonitorInfo {
        size: u32,
        area: Rect,
        work: Rect,
        flags: u32,
        device: [u16; 32],
    }
    type Callback = unsafe extern "system" fn(isize, isize, *const Rect, isize) -> i32;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumDisplayMonitors(
            dc: isize,
            clip: *const Rect,
            callback: Callback,
            data: isize,
        ) -> i32;
        fn GetMonitorInfoW(handle: isize, result: *mut MonitorInfo) -> i32;
    }
    unsafe extern "system" fn add(handle: isize, _: isize, _: *const Rect, data: isize) -> i32 {
        let mut m = MonitorInfo {
            size: std::mem::size_of::<MonitorInfo>() as u32,
            ..Default::default()
        };
        // SAFETY: the synchronous callback receives a valid handle and the
        // original exclusive Vec pointer. MonitorInfo mirrors MONITORINFOEXW.
        if unsafe { GetMonitorInfoW(handle, &mut m) } != 0 {
            let id = String::from_utf16_lossy(&m.device)
                .trim_end_matches('\0')
                .to_owned();
            let list = unsafe { &mut *(data as *mut Vec<Monitor>) };
            list.push(Monitor {
                label: id.trim_start_matches(r"\\.\DISPLAY").into(),
                id,
                width: (m.area.right - m.area.left) as u32,
                height: (m.area.bottom - m.area.top) as u32,
                x: m.area.left,
                y: m.area.top,
            });
        }
        1
    }
    let mut list: Vec<Monitor> = vec![];
    // SAFETY: EnumDisplayMonitors does not keep pointers after returning.
    unsafe { EnumDisplayMonitors(0, std::ptr::null(), add, &mut list as *mut _ as isize) };
    list
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn xrandr_active_geometry() {
    let m = xrandr_line(" 1: +*DP-4 1920/597x1080/336+2560+28 DP-4").unwrap();
    assert_eq!(m.id, "DP-4");
    assert_eq!((m.width, m.height, m.x, m.y), (1920, 1080, 2560, 28));
    assert!(xrandr_line("Monitors: 2").is_none());
}
