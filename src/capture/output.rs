//! Transient Wayland outputs. No session configuration files are modified.
use super::Config;
use std::{env, process::Command, thread, time::Duration};

enum Backend {
    Sway,
    Hyprland,
}

pub(super) struct Output {
    pub name: String,
    backend: Backend,
}

fn backend() -> Option<Backend> {
    if env::var_os("SWAYSOCK").is_some() {
        Some(Backend::Sway)
    } else if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        Some(Backend::Hyprland)
    } else {
        None
    }
}

pub(super) fn available() -> bool {
    backend().is_some()
}

fn call(bin: &str, args: &[&str]) -> Result<String, String> {
    let response = Command::new(bin)
        .args(args)
        .output()
        .map_err(|e| format!("No se pudo ejecutar {bin}. {e}"))?;
    let stdout = String::from_utf8_lossy(&response.stdout).trim().to_string();
    if !response.status.success() {
        let stderr = String::from_utf8_lossy(&response.stderr);
        return Err(format!("Falló {bin}. {} {stdout}", stderr.trim()));
    }
    Ok(stdout)
}

fn sway_outputs() -> Result<Vec<String>, String> {
    let json = call("swaymsg", &["-rt", "get_outputs"])?;
    #[derive(serde::Deserialize)]
    struct Screen {
        name: String,
    }
    serde_json::from_str::<Vec<Screen>>(&json)
        .map(|list| list.into_iter().map(|s| s.name).collect())
        .map_err(|e| format!("No se pudieron consultar los monitores de Sway. {e}"))
}

fn sway_new_name(before: &[String], after: Vec<String>) -> Option<String> {
    let mut new = after.into_iter().filter(|n| {
        !before.contains(n)
            && n.strip_prefix("HEADLESS-")
                .is_some_and(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit()))
    });
    let result = new.next()?;
    new.next().is_none().then_some(result)
}

fn hypr(args: &[&str]) -> Result<(), String> {
    let reply = call("hyprctl", args)?;
    if reply.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        Err(format!("Hyprland no aceptó la salida virtual. {reply}"))
    }
}

pub(super) fn create(cfg: &Config) -> Result<Output, String> {
    let mode = format!("{}x{}@{}", cfg.width, cfg.height, cfg.fps);
    let backend = backend().ok_or("Este escritorio no ofrece salidas virtuales directas.")?;
    let monitor = match backend {
        Backend::Sway => {
            let before = sway_outputs()?;
            call("swaymsg", &["create_output"])?;
            let mut added = None;
            for _ in 0..25 {
                added = sway_new_name(&before, sway_outputs()?);
                if added.is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(40));
            }
            let name = added.ok_or("Sway no anunció una salida HEADLESS nueva.")?;
            let monitor = Output { name, backend };
            call(
                "swaymsg",
                &[&format!(
                    "output {} enable mode --custom {mode}Hz scale 1",
                    monitor.name
                )],
            )?;
            monitor
        }
        Backend::Hyprland => {
            let name = format!("LUMA-{}", std::process::id());
            hypr(&["output", "create", "headless", &name])?;
            let monitor = Output { name, backend };
            let name = &monitor.name;
            // The name and mode consist only of local numeric values.
            let rule = format!(
                "hl.monitor({{output='{name}',mode='{mode}',position='auto-right',scale=1}})"
            );
            hypr(&["eval", &rule]).or_else(|_| {
                hypr(&["keyword", "monitor", &format!("{name},{mode},auto-right,1")])
            })?;
            monitor
        }
    };
    let id = format!("monitor:{}", monitor.name);
    for _ in 0..30 {
        if super::wayland::sources()?.iter().any(|s| s.id == id) {
            return Ok(monitor);
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err("El escritorio no activó la pantalla virtual.".into())
}

impl Drop for Output {
    fn drop(&mut self) {
        let _ = match self.backend {
            Backend::Sway => call("swaymsg", &["output", &self.name, "unplug"]),
            Backend::Hyprland => call("hyprctl", &["output", "remove", &self.name]),
        };
    }
}

#[cfg(test)]
#[test]
fn only_selects_unambiguous_new_headless_outputs() {
    let old = vec!["HEADLESS-1".to_string()];
    let mut outputs = old.clone();
    outputs.extend(["HDMI-A-2".into(), "HEADLESS-2; remove".into()]);
    assert_eq!(sway_new_name(&old, outputs.clone()), None);
    outputs.push("HEADLESS-3".into());
    assert_eq!(
        sway_new_name(&old, outputs.clone()).as_deref(),
        Some("HEADLESS-3")
    );
    outputs.push("HEADLESS-4".into());
    assert_eq!(sway_new_name(&old, outputs), None);
}
