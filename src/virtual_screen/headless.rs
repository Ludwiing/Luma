//! djmaze/niri feat/virtual. The installed /usr/bin/niri may be a different
//! build. Talk to the running compositor, retaining one connection throughout
//! the lifetime of the output so teardown cannot affect a restarted session.
use super::{niri::right_edge, Config};
use serde_json::{json, Value};
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixStream,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

const REVISION: &str = "6970ce9ac4d215921ba4383367dd819464e54f91";
const NOT_SUPPORTED: &str =
    "Inicia la sesión de Niri con pantallas virtuales para extender el escritorio.";
const LOST: &str = "No se pudo comunicar con Niri.";
const BAD_OUTPUT: &str = "Niri no confirmó la nueva pantalla virtual.";

fn supports_virtual(version: &str) -> bool {
    // There is no feature list in this version of the IPC. Do not probe
    // support by creating a screen or trying to remove someone else's.
    let Some(commit) = version
        .strip_prefix("26.04 (")
        .and_then(|s| s.strip_suffix(')'))
    else {
        return false;
    };
    let commit = commit
        .strip_suffix("-dirty")
        .or_else(|| commit.strip_suffix("-modified"))
        .unwrap_or(commit);
    let hash = commit.rsplit_once("-g").map_or(commit, |(_, hash)| hash);
    hash.len() >= 7 && REVISION.starts_with(hash)
}

struct Ipc(BufReader<UnixStream>);

impl Ipc {
    fn connect() -> Result<Self, String> {
        let path = env::var_os("NIRI_SOCKET").ok_or(NOT_SUPPORTED)?;
        let wayland = env::var_os("WAYLAND_DISPLAY").ok_or(NOT_SUPPORTED)?;
        let socket = Path::new(&path)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(NOT_SUPPORTED)?;
        let display = Path::new(&wayland)
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(NOT_SUPPORTED)?;
        // Nested sessions can inherit their parent's NIRI_SOCKET.
        if !socket.starts_with(&format!("niri.{display}.")) {
            return Err(NOT_SUPPORTED.into());
        }
        let stream = UnixStream::connect(path).map_err(|_| LOST)?;
        let timeout = Some(Duration::from_millis(600));
        stream.set_read_timeout(timeout).map_err(|_| LOST)?;
        stream.set_write_timeout(timeout).map_err(|_| LOST)?;
        Ok(Self(BufReader::new(stream)))
    }

    fn send(&mut self, request: Value) -> Result<Value, String> {
        let mut message = request.to_string();
        message.push('\n');
        self.0
            .get_mut()
            .write_all(message.as_bytes())
            .map_err(|_| LOST)?;
        let mut line = Vec::new();
        self.0
            .by_ref()
            .take(2 * 1024 * 1024)
            .read_until(b'\n', &mut line)
            .map_err(|_| LOST)?;
        serde_json::from_slice::<Result<Value, String>>(&line)
            .map_err(|_| LOST)?
            .map_err(|e| format!("Niri · {}", e.chars().take(180).collect::<String>()))
    }

    fn outputs(&mut self) -> Result<Value, String> {
        let mut reply = self.send(json!("Outputs"))?;
        if !reply["Outputs"].is_object() {
            return Err(LOST.into());
        }
        Ok(reply["Outputs"].take())
    }

    fn inspect(&mut self) -> Result<Value, String> {
        let answer = self.send(json!("Version"))?;
        if !answer["Version"].as_str().is_some_and(supports_virtual) {
            return Err(NOT_SUPPORTED.into());
        }
        let outputs = self.outputs()?;
        if outputs.get("winit").is_some() {
            // The fork supports TTY and Headless, not nested Winit.
            return Err(NOT_SUPPORTED.into());
        }
        Ok(outputs)
    }
}

pub(super) fn available() -> bool {
    Ipc::connect().and_then(|mut s| s.inspect()).is_ok()
}

fn valid_new_name(name: &str, before: &Value) -> bool {
    before.get(name).is_none()
        && name.strip_prefix("HEADLESS-").is_some_and(|s| {
            !s.starts_with('0') && s.bytes().all(|c| c.is_ascii_digit()) && s.parse::<u32>().is_ok()
        })
}

pub(super) struct Display {
    pub(super) name: String,
    ipc: Ipc,
}

impl Drop for Display {
    fn drop(&mut self) {
        // Names come from VirtualOutputCreated, not a set difference. The
        // fork allocates monotonically increasing IDs within one server.
        let _ = self
            .ipc
            .send(json!({"RemoveVirtualOutput":{"name":self.name}}));
    }
}

impl Display {
    fn apply(&mut self, action: Value) -> Result<(), String> {
        let result = self
            .ipc
            .send(json!({"Output":{"output":self.name,"action":action}}))?;
        if result["OutputConfigChanged"] != "Applied" {
            return Err(BAD_OUTPUT.into());
        }
        Ok(())
    }

    fn verify(&mut self, cfg: &Config) -> Result<Value, String> {
        let mut outputs = self.ipc.outputs()?;
        let screen = outputs[&self.name].take();
        let mode = &screen["modes"][0];
        if screen["name"] != self.name
            || screen["make"] != "niri"
            || screen["model"] != "virtual"
            || screen["current_mode"] != 0
            || screen["is_custom_mode"] != true
            || mode["width"] != cfg.width
            || mode["height"] != cfg.height
            || mode["refresh_rate"] != cfg.fps * 1000
        {
            return Err(BAD_OUTPUT.into());
        }
        Ok(screen)
    }
}

pub(super) fn create(cfg: &Config, stop: &AtomicBool) -> Result<Display, String> {
    start(Ipc::connect()?, cfg, stop)
}

fn start(mut ipc: Ipc, cfg: &Config, stop: &AtomicBool) -> Result<Display, String> {
    // refresh_rate is in Hz on input and mHz in Outputs. Zero would cause
    // the fork to divide by zero while scheduling the first frame.
    if !(64..=3840).contains(&cfg.width)
        || !(64..=3840).contains(&cfg.height)
        || cfg.width * cfg.height > 8_300_000
        || !(1..=120).contains(&cfg.fps)
    {
        return Err("El tamaño o la frecuencia de la pantalla no son válidos.".into());
    }
    let before = ipc.inspect()?;
    if stop.load(Ordering::Acquire) {
        return Err("Cancelado.".into());
    }
    ipc.0
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|_| LOST)?;
    let created = ipc.send(json!({"CreateVirtualOutput":{
        "width":cfg.width, "height":cfg.height, "refresh_rate":cfg.fps
    }}))?;
    let name = created["VirtualOutputCreated"]
        .as_str()
        .filter(|name| valid_new_name(name, &before))
        .ok_or(BAD_OUTPUT)?
        .to_owned();
    // Establish cleanup immediately, including cancellation or failed setup.
    let mut display = Display { name, ipc };
    let edge = right_edge(&before);
    // Keep the received aspect ratio. At 1920x1440 the iPad has 1280x960
    // logical points; native 2752x2064 has 1376x1032 at double density.
    let scale = match cfg.width.min(cfg.height) {
        1800.. => 2.,
        1280.. => 1.5,
        _ => 1.,
    };
    let mut requested_scale = false;
    let mut requested_pos = false;
    // Niri applies Output actions on its next idle turn. Let it publish the
    // actual layout, then only request changes to the screen we just made.
    for _ in 0..40 {
        if stop.load(Ordering::Acquire) {
            return Err("Cancelado.".into());
        }
        thread::sleep(Duration::from_millis(35));
        let info = display.verify(cfg)?;
        let rect = &info["logical"];
        if !rect.is_object() {
            continue;
        }
        if rect["scale"].as_f64() != Some(scale) {
            if !requested_scale {
                display.apply(json!({"Scale":{"scale":{"Specific":scale}}}))?;
                requested_scale = true;
            }
            continue;
        }
        if let Some((x, y)) = edge {
            if rect["x"] != x || rect["y"] != y {
                if !requested_pos {
                    display.apply(json!({"Position":{"position":{"Specific":{"x":x,"y":y}}}}))?;
                    requested_pos = true;
                }
                continue;
            }
        }
        if stop.load(Ordering::Acquire) {
            return Err("Cancelado.".into());
        }
        return Ok(display);
    }
    Err("Niri no pudo colocar la pantalla a la derecha del escritorio.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tablet() -> Config {
        Config {
            source: "niri-headless".into(),
            width: 1920,
            height: 1440,
            fps: 60,
            quality: 90,
        }
    }

    // A private socket pair verifies actual framing, command order and
    // cleanup. Tests never connect to the session's NIRI_SOCKET.
    fn script(steps: Vec<(Value, Value)>) -> (Ipc, thread::JoinHandle<()>) {
        let (client, server) = UnixStream::pair().unwrap();
        let timeout = Some(Duration::from_secs(2));
        client.set_read_timeout(timeout).unwrap();
        server.set_read_timeout(timeout).unwrap();
        let worker = thread::spawn(move || {
            let mut reader = BufReader::new(server);
            let mut request = String::new();
            for (expected, reply) in steps {
                request.clear();
                reader.read_line(&mut request).unwrap();
                assert_eq!(serde_json::from_str::<Value>(&request).unwrap(), expected);
                writeln!(reader.get_mut(), "{}", json!({"Ok":reply})).unwrap();
            }
            assert_eq!(reader.read_line(&mut request).unwrap(), 0);
        });
        (Ipc(BufReader::new(client)), worker)
    }

    fn initial() -> Vec<(Value, Value)> {
        let existing = json!({
            "HEADLESS-4": {"logical":{"x":0,"y":0,"width":1920}},
            "eDP-1": {"logical":{"x":1920,"y":-2,"width":1706,"scale":1.5},
                      "current_mode":0, "modes":[{"width":2560,"height":1440}]},
            "Virtual-1": {"logical":null},
        });
        vec![
            (json!("Version"), json!({"Version":"26.04 (6970ce9)"})),
            (json!("Outputs"), json!({"Outputs":existing})),
            (
                json!({"CreateVirtualOutput":{"width":1920,"height":1440,"refresh_rate":60}}),
                json!({"VirtualOutputCreated":"HEADLESS-5"}),
            ),
        ]
    }

    fn screen(scale: f64, x: i64) -> (Value, Value) {
        (
            json!("Outputs"),
            json!({"Outputs":{"HEADLESS-5":{
                "name":"HEADLESS-5","make":"niri","model":"virtual","is_custom_mode":true,
                "modes":[{"width":1920,"height":1440,"refresh_rate":60000}],
                "current_mode":0,"logical":{"scale":scale,"x":x,"y":-2}
            }}}),
        )
    }

    fn remove() -> (Value, Value) {
        (
            json!({"RemoveVirtualOutput":{"name":"HEADLESS-5"}}),
            json!("Handled"),
        )
    }

    #[test]
    fn recognizes_only_the_expected_revision() {
        for commit in [
            REVISION,
            "6970ce9",
            "6970ce9-dirty",
            "6970ce9-modified",
            "v26.04-12-g6970ce9",
        ] {
            assert!(supports_virtual(&format!("26.04 ({commit})")));
        }
        for version in [
            "26.04 (8ed0da4)",
            "26.04 (6970ce90)",
            "26.04 (697)",
            "unknown",
        ] {
            assert!(!supports_virtual(version));
        }
    }

    #[test]
    fn rejects_existing_or_invalid_names() {
        let current = json!({"HEADLESS-2":{}});
        for name in [
            "HEADLESS-2",
            "HEADLESS-",
            "HEADLESS-0",
            "HEADLESS-01",
            "DP-1",
            "HEADLESS-1\n",
        ] {
            assert!(!valid_new_name(name, &current));
        }
        assert!(valid_new_name("HEADLESS-3", &current));
    }

    #[test]
    fn creates_positions_and_removes_only_our_screen() {
        let mut steps = initial();
        steps.extend([
            screen(1., 0),
            (json!({"Output":{"output":"HEADLESS-5","action":{"Scale":{"scale":{"Specific":1.5}}}}}),
             json!({"OutputConfigChanged":"Applied"})),
            screen(1.5, 0),
            (json!({"Output":{"output":"HEADLESS-5","action":{"Position":{"position":{"Specific":{"x":3627,"y":-2}}}}}}),
             json!({"OutputConfigChanged":"Applied"})),
            screen(1.5, 3627),
            remove(),
        ]);
        let (ipc, server) = script(steps);
        let output = start(ipc, &tablet(), &AtomicBool::new(false)).unwrap();
        assert_eq!(output.name, "HEADLESS-5");
        drop(output);
        server.join().unwrap();
    }

    #[test]
    fn failed_initialization_also_removes_the_created_screen() {
        let mut steps = initial();
        steps.extend([(json!("Outputs"), json!({"Outputs":{}})), remove()]);
        let (ipc, server) = script(steps);
        assert!(start(ipc, &tablet(), &AtomicBool::new(false)).is_err());
        server.join().unwrap();
    }

    #[test]
    fn no_creation_on_unsupported_backend_cancellation_or_zero_hz() {
        let mut winit = initial();
        winit.truncate(2);
        winit[1].1 = json!({"Outputs":{"winit":{}}});
        let (ipc, server) = script(winit);
        assert!(start(ipc, &tablet(), &AtomicBool::new(false)).is_err());
        server.join().unwrap();
        let (ipc, server) = script(initial()[..2].to_vec());
        assert!(start(ipc, &tablet(), &AtomicBool::new(true)).is_err());
        server.join().unwrap();
        let (ipc, server) = script(vec![]);
        let mut invalid = tablet();
        invalid.fps = 0;
        assert!(start(ipc, &invalid, &AtomicBool::new(false)).is_err());
        server.join().unwrap();
    }
}
