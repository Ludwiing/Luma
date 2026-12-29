//! Optional Windows backend for MolotovCherry's virtual-display-rs CLI.
//! See Windows.md for the supported interface and driver revision.
use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const CLI: &str = "virtual-display-driver-cli.exe";

fn cli() -> Option<PathBuf> {
    let tools = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("tools")));
    tools
        .into_iter()
        .chain(env::split_paths(&env::var_os("PATH").unwrap_or_default()))
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(CLI))
        .find(|p| p.is_file())
}

pub fn available() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WaitNamedPipeW(pipe: *const u16, millis: u32) -> i32;
    }
    let pipe = wide(r"\\.\pipe\virtualdisplaydriver");
    // SAFETY: `pipe` is NUL terminated and lives until the synchronous call returns.
    cli().is_some() && unsafe { WaitNamedPipeW(pipe.as_ptr(), 1) != 0 }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

// The monitor interface exposes the driver's EDID (manufacturer CHY, product 0).
// Do not assume that a newly attached screen belongs to Luma.
fn driver_id(path: &str) -> bool {
    path.split('#')
        .nth(1)
        .is_some_and(|id| id.eq_ignore_ascii_case("CHY0000"))
}

fn driver_monitor(source: &str) -> bool {
    #[repr(C)]
    struct DisplayDeviceW {
        size: u32,
        name: [u16; 32],
        description: [u16; 128],
        state: u32,
        id: [u16; 128],
        key: [u16; 128],
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn EnumDisplayDevicesW(
            name: *const u16,
            index: u32,
            out: *mut DisplayDeviceW,
            flags: u32,
        ) -> i32;
    }

    let Some(adapter) = source.strip_prefix("monitor:") else {
        return false;
    };
    let name = wide(adapter);
    const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 1;
    const DISPLAY_DEVICE_ACTIVE: u32 = 1;
    let mut found = false;
    for index in 0..32 {
        // SAFETY: DISPLAY_DEVICEW consists entirely of integers and fixed arrays.
        let mut device: DisplayDeviceW = unsafe { std::mem::zeroed() };
        device.size = std::mem::size_of::<DisplayDeviceW>() as u32;
        // SAFETY: `name` is NUL terminated and `device` is a writable DISPLAY_DEVICEW.
        let ok = unsafe {
            EnumDisplayDevicesW(
                name.as_ptr(),
                index,
                &mut device,
                EDD_GET_DEVICE_INTERFACE_NAME,
            )
        };
        if ok == 0 {
            break;
        }
        if device.state & DISPLAY_DEVICE_ACTIVE == 0 {
            continue;
        }
        // Refuse clone configurations, including one virtual plus one physical monitor.
        if found || !driver_id(&String::from_utf16_lossy(&device.id)) {
            return false;
        }
        found = true;
    }
    found
}

fn invoke(exe: &Path, args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .arg("--json")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar {CLI}. {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => {
                return Err(
                    "El controlador virtual no aceptó la solicitud. Revisa Windows.md.".into(),
                )
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("El controlador virtual dejó de responder.".into());
            }
        }
    }
}

fn active() -> Vec<String> {
    crate::capture::sources()
        .into_iter()
        .map(|s| s.id)
        .filter(|id| id.starts_with("monitor:"))
        .collect()
}

fn new_output(before: &[String], current: Vec<String>) -> Option<String> {
    if before.is_empty()
        || current.len() != before.len() + 1
        || !before.iter().all(|id| current.contains(id))
    {
        return None;
    }
    current.into_iter().find(|id| !before.contains(id))
}

pub struct Display {
    pub source: String,
    name: String,
    exe: PathBuf,
}

pub fn create(width: u32, height: u32, fps: u32) -> Result<Display, String> {
    let exe = cli().ok_or("No se encontró virtual-display-driver-cli.exe. Revisa Windows.md.")?;
    invoke(&exe, &["list"])?;
    let before = active();
    if before.is_empty() {
        return Err("Windows no ha comunicado sus pantallas activas.".into());
    }
    let mut display = Display {
        source: String::new(),
        name: format!("Luma-{:032x}", rand::random::<u128>()),
        exe,
    };
    // Let the driver allocate the next free ID. A per-session name also lets
    // us clean up a delayed add if Windows never advertises an active monitor.
    let mode = format!("{width}x{height}@{fps}");
    invoke(&display.exe, &["add", "--name", &display.name, &mode])?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(150));
        if let Some(source) = new_output(&before, active()).filter(|id| driver_monitor(id)) {
            display.source = source;
            return Ok(display);
        }
    }
    Err("Windows no activó una pantalla virtual independiente. Comprueba el modo «Extender» o selecciona una pantalla ya activa.".into())
}

impl Drop for Display {
    fn drop(&mut self) {
        // Removing by label protects an unrelated display if the ID was reused.
        if invoke(&self.exe, &["remove", &self.name]).is_err() {
            eprintln!(
                "No se pudo confirmar el cierre de la pantalla {}.",
                self.name
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_a_single_extra_monitor_and_preserves_existing_monitors() {
        let before = vec!["a".into(), "b".into()];
        assert_eq!(
            new_output(&before, vec!["c".into(), "a".into(), "b".into()]),
            Some("c".into())
        );
        assert_eq!(
            new_output(&before, vec!["c".into(), "b".into(), "d".into()]),
            None
        );
        assert_eq!(
            new_output(
                &before,
                vec!["a".into(), "b".into(), "c".into(), "d".into()]
            ),
            None
        );
        assert_eq!(new_output(&[], vec!["a".into()]), None);
    }

    #[test]
    fn matches_exact_driver_hardware_id() {
        assert!(driver_id(r"\\?\DISPLAY#CHY0000#5&123&0&UID00000001#{abc}"));
        assert!(!driver_id(r"\\?\DISPLAY#DEL4001#CHY0000#{abc}"));
        assert!(!driver_id(
            r"\\?\DISPLAY#CHY00001#5&123&0&UID00000001#{abc}"
        ));
    }
}
