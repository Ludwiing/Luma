//! The compositor owns the layout. Never repurpose an active monitor or change a physical connector.
use crate::capture::{Config, Source};
#[cfg(target_os = "linux")]
mod headless;

#[cfg(target_os = "linux")]
fn niri_session() -> bool {
    std::env::var_os("NIRI_SOCKET").is_some()
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("SWAYSOCK").is_none()
        && std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none()
}

pub const NIRI_LOGIN: &str = "niri-login";
pub const NIRI_HEADLESS: &str = "niri-headless";
pub const LOGIN_HINT: &str = "Para extender el escritorio, inicia sesión en Niri + Luma.";

pub fn is_niri_extension(id: &str) -> bool {
    matches!(id, NIRI_HEADLESS | NIRI_LOGIN)
}

pub fn has_niri_launcher() -> bool {
    std::env::var_os("HOME").is_some_and(|home| {
        let local = std::path::Path::new(&home).join(".local");
        local.join("lib/luma-niri/niri").is_file()
            && local.join("bin/niri-luma-session").is_file()
            && std::path::Path::new("/usr/local/share/wayland-sessions/niri-luma.desktop").is_file()
    })
}

fn prepend_extension(items: &mut Vec<Source>, id: &str) {
    items.insert(
        0,
        Source {
            id: id.into(),
            label: "Extender escritorio".into(),
        },
    );
}

#[cfg(target_os = "linux")]
fn niri_sources(mut items: Vec<Source>, headless: bool, legacy: bool) -> Vec<Source> {
    // Keep the same first choice on both sides of a login change. Only a
    // verified live backend can stream. The login choice opens instructions.
    if let Some(i) = items.iter().position(|s| s.id == "portal-window") {
        let window = items.remove(i);
        items.insert(0, window);
    }
    let id = if headless {
        NIRI_HEADLESS
    } else if legacy {
        "virtual"
    } else {
        NIRI_LOGIN
    };
    prepend_extension(&mut items, id);
    items
}

pub fn sources() -> Vec<Source> {
    let mut items = crate::capture::sources();
    #[cfg(target_os = "linux")]
    if niri_session() {
        let headless = headless::available();
        return niri_sources(items, headless, !headless && available());
    }
    if available() && !items.iter().any(|s| s.id == "extend") {
        prepend_extension(&mut items, "virtual");
    }
    items
}

// The legacy virtual driver path. The Niri fork has its own capability check.
pub fn available() -> bool {
    #[cfg(target_os = "linux")]
    {
        niri_session() && !std::path::Path::new("/sys/module/nvidia").exists() && niri::available()
    }
    #[cfg(windows)]
    {
        crate::windows_display::available()
    }
    #[cfg(target_os = "macos")]
    {
        crate::mac_display::available()
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

pub fn configure(
    cfg: &mut Config,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<Option<Box<dyn std::any::Any>>, String> {
    if cfg.source == NIRI_LOGIN {
        return Err(LOGIN_HINT.into());
    }
    #[cfg(target_os = "linux")]
    if cfg.source == NIRI_HEADLESS {
        if !niri_session() {
            return Err(
                "Inicia la sesión de Niri con pantallas virtuales para extender el escritorio."
                    .into(),
            );
        }
        let display = headless::create(cfg, stop)?;
        cfg.source = format!("monitor:{}", display.name);
        return Ok(Some(Box::new(display)));
    }
    if cfg.source != "virtual" {
        return Ok(None);
    }
    #[cfg(target_os = "linux")]
    {
        if !available() {
            return Err("VKMS no está disponible en esta sesión.".into());
        }
        let display = niri::create(cfg, stop)?;
        cfg.source = format!("monitor:{}", display.name);
        Ok(Some(Box::new(display)))
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        let _ = stop;
        #[cfg(target_os = "macos")]
        use crate::mac_display as platform;
        #[cfg(windows)]
        use crate::windows_display as platform;
        let display = platform::create(cfg.width, cfg.height, cfg.fps)?;
        cfg.source.clone_from(&display.source);
        Ok(Some(Box::new(display)))
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    Err("No se detectó un controlador de pantalla virtual.".into())
}

#[cfg(target_os = "linux")]
mod niri {
    use super::Config;
    use serde_json::Value;
    use std::{
        path::Path,
        process::Command,
        sync::atomic::{AtomicBool, Ordering},
        thread,
        time::Duration,
    };
    fn outputs() -> Result<Value, String> {
        let out = Command::new("niri")
            .args(["msg", "-j", "outputs"])
            .output()
            .map_err(|e| e.to_string())?;
        let json = serde_json::from_slice::<Value>(&out.stdout)
            .map_err(|_| "No se pudo leer la lista de pantallas de Niri.")?;
        if !out.status.success() || !json.is_object() {
            return Err("Niri no respondió.".into());
        }
        Ok(json)
    }
    // Only consider connectors actually backed by vkms, not a physical or remote device
    // that happens to use a similar output name.
    fn names() -> Vec<String> {
        std::fs::read_dir("/sys/class/drm")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let id = entry.file_name().to_str()?.to_owned();
                let (card, name) = id.split_once('-')?;
                if !name.starts_with("Virtual-") {
                    return None;
                }
                let dev = Path::new("/sys/class/drm").join(card).join("device");
                // New kernels attach VKMS to a faux device. Its driver/module
                // symlink can be absent even though the card is operational.
                let owns = |p: &Path| std::fs::canonicalize(p).is_ok_and(|s| s.ends_with("vkms"));
                (owns(&dev) || owns(&dev.join("driver/module")) || owns(&dev.join("driver")))
                    .then(|| name.to_owned())
            })
            .collect()
    }
    fn loaded() -> bool {
        Path::new("/sys/module/vkms").exists()
    }
    fn modprobe() -> Option<&'static str> {
        ["/usr/bin/modprobe", "/usr/sbin/modprobe", "/sbin/modprobe"]
            .into_iter()
            .find(|p| Path::new(p).exists())
    }
    pub(super) fn available() -> bool {
        if loaded() {
            let Ok(outputs) = outputs() else { return false };
            return names()
                .iter()
                .any(|n| outputs.get(n).is_some_and(|o| o["logical"].is_null()));
        }
        modprobe().is_some()
            && Path::new("/usr/bin/pkexec").exists()
            && Command::new("modinfo")
                .arg("vkms")
                .output()
                .is_ok_and(|o| o.status.success())
    }
    fn set(name: &str, args: &[&str]) -> Result<(), String> {
        let o = Command::new("niri")
            .args(["msg", "output", name])
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        if !o.status.success() {
            return Err(format!("Niri no pudo aplicar el ajuste «{}».", args[0]));
        }
        Ok(())
    }
    pub(super) struct Display {
        pub(super) name: String,
    }
    impl Drop for Display {
        fn drop(&mut self) {
            if names().contains(&self.name) {
                let _ = set(&self.name, &["off"]);
            }
        }
    }
    fn load(stop: &AtomicBool) -> Result<(), String> {
        let mut auth = Command::new("/usr/bin/pkexec")
            .arg(modprobe().ok_or("Falta modprobe.")?)
            .args(["vkms", "enable_cursor=1"])
            .spawn()
            .map_err(|e| e.to_string())?;
        loop {
            if let Some(status) = auth.try_wait().map_err(|e| e.to_string())? {
                if status.success() {
                    return Ok(());
                }
                return Err("No se autorizó la pantalla virtual. Vuelve a intentarlo, elige duplicar o prueba el patrón de color.".into());
            }
            if stop.load(Ordering::Relaxed) {
                let _ = auth.kill();
                let _ = auth.wait();
                return Err("Cancelado.".into());
            }
            thread::sleep(Duration::from_millis(80));
        }
    }
    pub(super) fn right_edge(before: &Value) -> Option<(i64, i64)> {
        before
            .as_object()?
            .values()
            .filter_map(|o| {
                let rect = &o["logical"];
                // Niri's IPC truncates fractional logical widths, but its
                // layout rounds them. An overlap of one pixel rejects a position.
                let width = rect["width"].as_i64()?;
                let mode = o["current_mode"]
                    .as_u64()
                    .and_then(|i| o["modes"].get(i as usize));
                let axis = match rect["transform"].as_str() {
                    Some("90" | "270" | "Flipped90" | "Flipped270") => "height",
                    _ => "width",
                };
                let rounded = mode.and_then(|m| {
                    let scale = rect["scale"].as_f64()?;
                    let size = m[axis].as_f64()?;
                    (scale > 0.).then(|| (size / scale).round())
                });
                let width = rounded
                    .filter(|w: &f64| (*w - width as f64).abs() <= 1.)
                    .map_or(width, |w| w as i64);
                Some((rect["x"].as_i64()?.checked_add(width)?, rect["y"].as_i64()?))
            })
            .max()
    }
    fn wait_for(
        stop: &AtomicBool,
        mut query: impl FnMut(&Value) -> Option<String>,
    ) -> Result<String, String> {
        for _ in 0..65 {
            if let Some(name) = query(&outputs()?) {
                return Ok(name);
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            thread::sleep(Duration::from_millis(80));
        }
        Err("Niri no pudo activar la pantalla virtual. En Modo, elige Compartir una ventana para enviar solo esa aplicación al iPad.".into())
    }
    pub(super) fn create(cfg: &Config, stop: &AtomicBool) -> Result<Display, String> {
        let before = outputs()?;
        if !loaded() {
            load(stop)?;
        }
        let name = wait_for(stop, |now| {
            names()
                .into_iter()
                .find(|n| before[n]["logical"].is_null() && now.get(n).is_some())
        })?;
        let guard = Display { name };
        let n = &guard.name;
        set(n, &["on"])?;
        let mode = format!("{}x{}@{}", cfg.width, cfg.height, cfg.fps);
        // VKMS supports arbitrary modes. Use an advertised mode as fallback for
        // compositors without custom-mode support.
        if set(n, &["custom-mode", &mode]).is_err() {
            set(n, &["mode", "auto"])?;
        }
        let _ = set(
            n,
            &[
                "scale",
                if cfg.width.max(cfg.height) >= 2304 {
                    "1.5"
                } else {
                    "1"
                },
            ],
        );
        if let Some((x, y)) = right_edge(&before) {
            let _ = set(
                n,
                &["position", "set", "--", &x.to_string(), &y.to_string()],
            );
        }
        wait_for(stop, |o| (!o[n]["logical"].is_null()).then(|| n.clone()))?;
        thread::sleep(Duration::from_millis(180));
        Ok(guard)
    }
    #[test]
    fn joins_desktop_on_the_right() {
        let j = serde_json::json!({"A":{"logical":{"x":-1280,"y":-20,"width":1280}},"B":{"logical":{"x":0,"y":-40,"width":1706}},"C":{"logical":null}});
        assert_eq!(right_edge(&j), Some((1706, -40)));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod source_tests {
    use super::*;

    #[test]
    fn niri_always_offers_extension_first_and_keeps_window_sharing() {
        for (headless, legacy, id) in [
            (false, false, NIRI_LOGIN),
            (true, false, NIRI_HEADLESS),
            (true, true, NIRI_HEADLESS),
            (false, true, "virtual"),
        ] {
            let items = ["monitor:eDP-1", "portal-window", "demo"].map(|name| Source {
                id: name.into(),
                label: name.into(),
            });
            let modes = niri_sources(items.into(), headless, legacy);
            assert_eq!(modes[0].label, "Extender escritorio");
            assert_eq!(
                modes.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
                [id, "portal-window", "monitor:eDP-1", "demo"]
            );
        }
    }
}
