//! USB discovery and per-session tunnels. Run discovery and connection on a worker thread.
use serde::Serialize;
use std::{
    env, fs,
    io::{ErrorKind, Read},
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub ready: bool,
    pub hint: String,
}

// Use absolute paths, including when the GUI has a different PATH than a terminal.
fn tool(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();
    if let Ok(exe) = env::current_exe() {
        if let Some(parent) = exe.parent() {
            // The bundled Arch adb is an ELF binary. A Mac uses its SDK copy.
            if !cfg!(target_os = "macos") || name != "adb" {
                dirs.push(parent.join("tools"));
            }
        }
    }
    #[cfg(target_os = "macos")]
    dirs.extend([
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    if name == "adb" {
        for key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
            if let Some(root) = env::var_os(key) {
                dirs.push(PathBuf::from(root).join("platform-tools"));
            }
        }
        if let Some(home) = env::var_os("HOME") {
            dirs.push(PathBuf::from(&home).join("Android/Sdk/platform-tools"));
            dirs.push(PathBuf::from(home).join("Library/Android/sdk/platform-tools"));
        }
        if let Some(dir) = env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(dir).join("Android/Sdk/platform-tools"));
        }
    }
    dirs.into_iter()
        .filter(|d| d.is_absolute())
        .map(|d| d.join(&file))
        .find(|p| {
            let Ok(meta) = fs::metadata(p) else {
                return false;
            };
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if meta.permissions().mode() & 0o111 == 0 {
                    return false;
                }
            }
            meta.is_file()
        })
}

pub fn has_adb() -> bool {
    tool("adb").is_some()
}

fn command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    cmd
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

// Drain stdout while the command runs. A new ADB daemon can inherit a pipe,
// so both the process and the reader have a deadline.
fn run(exe: &Path, args: &[&str], millis: u64) -> Option<String> {
    let end = Instant::now() + Duration::from_millis(millis);
    let mut child = command(exe)
        .args(args)
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let output = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        if output.take(128 * 1024).read_to_end(&mut buf).is_ok() {
            let _ = tx.send(buf);
        }
    });
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                let bytes = rx
                    .recv_timeout(end.saturating_duration_since(Instant::now()))
                    .ok()?;
                return Some(String::from_utf8_lossy(&bytes).trim().into());
            }
            Ok(Some(_)) => return None,
            Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(12)),
            _ => {
                stop(&mut child);
                return None;
            }
        }
    }
}

fn serial_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with('-')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}

fn label(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect()
}

fn android_rows(rows: &str) -> Vec<Device> {
    rows.lines()
        .filter_map(|line| {
            let mut fields = line.split_ascii_whitespace();
            let serial = fields.next()?;
            let state = fields.next()?;
            // adb also lists emulators, Wi-Fi connections and mDNS services.
            let denied = state == "no" && line.contains("no permissions");
            if !(serial_ok(serial) || (denied && serial.bytes().all(|c| c == b'?')))
                || serial.starts_with("emulator-")
                || serial.contains("_adb-tls-")
            {
                return None;
            }
            let hint = match state {
                "device" => "El navegador se abrirá al conectar.",
                "unauthorized" | "authorizing" => {
                    "Desbloquea el dispositivo y autoriza la depuración USB."
                }
                "offline" => "Vuelve a conectar el cable USB y desbloquea el dispositivo.",
                _ if denied => "Revisa los permisos USB y las reglas udev para Android.",
                _ => return None,
            };
            let model = fields
                .find_map(|s| s.strip_prefix("model:"))
                .unwrap_or("Android");
            Some(Device {
                id: serial.into(),
                name: label(&model.replace('_', " ")),
                platform: "Android".into(),
                ready: state == "device",
                hint: hint.into(),
            })
        })
        .collect()
}

fn apple_model(id: &str) -> String {
    static MODELS: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let db = MODELS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/apple.json")).unwrap_or_default()
    });
    db.get(id)
        .and_then(|v| v.as_str())
        .unwrap_or(id)
        .replace("-inch", " pulgadas")
        .replace(" (1st generation)", " (1.ª gen.)")
        .replace(" (2nd generation)", " (2.ª gen.)")
        .replace(" (3rd generation)", " (3.ª gen.)")
        .replace(" (4th generation)", " (4.ª gen.)")
        .replace("th generation", ".ª gen.")
}

fn apple_devices() -> Vec<Device> {
    let Some(ids) = tool("idevice_id").and_then(|exe| run(&exe, &["-l"], 1500)) else {
        return vec![];
    };
    let info = tool("ideviceinfo");
    let ready = tool("iproxy").is_some();
    let mut devices = Vec::new();
    for id in ids.lines().map(str::trim).filter(|s| serial_ok(s)).take(16) {
        // Simple mode avoids automatically pairing every detected device.
        let get = |key: &str| {
            info.as_ref()
                .and_then(|exe| run(exe, &["-s", "-u", id, "-k", key], 900))
                .map(|value| label(&value))
                .filter(|v| !v.is_empty())
        };
        let model = get("ProductType").unwrap_or_default();
        if !model.is_empty()
            && !model.starts_with("iPad")
            && !model.starts_with("iPhone")
            && !model.starts_with("iPod")
        {
            continue;
        }
        let model = apple_model(&model);
        let name = match (get("DeviceName"), model.is_empty()) {
            (Some(n), false) if n != model && !model.starts_with(&n) => format!("{model} · {n}"),
            (Some(_), false) => model,
            (Some(n), _) => n,
            (None, false) => model,
            (None, true) => "iPad o iPhone".into(),
        };
        devices.push(Device {
            id: id.into(),
            name,
            platform: "iOS".into(),
            ready,
            hint: if ready {
                "Desbloquea el dispositivo y abre Luma en él."
            } else {
                "Instala iproxy (libusbmuxd) en el ordenador."
            }
            .into(),
        });
    }
    devices
}

#[cfg(target_os = "linux")]
fn read_usb(dir: &Path, key: &str) -> String {
    fs::read_to_string(dir.join(key))
        .map(|s| label(&s))
        .unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn android_usb(dir: &Path, vid: &str, product: &str) -> bool {
    // A vendor ID alone could also describe a webcam, drive or hub.
    const MTP_VENDORS: &[&str] = &[
        "18d1", "04e8", "22b8", "2717", "12d1", "2a70", "2a45", "1004", "17ef", "0bb4", "0fce",
        "22d9", "2d95",
    ];
    const NAMES: &[&str] = &[
        "Android", "Pixel ", "Galaxy ", "SM-", "Redmi ", "POCO ", "OnePlus ",
    ];
    if NAMES.iter().any(|n| product.starts_with(n))
        && !["Buds", "Watch"].iter().any(|n| product.contains(n))
    {
        return true;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        if !entry.file_name().to_string_lossy().contains(':') {
            return false;
        }
        let p = entry.path();
        (read_usb(&p, "bInterfaceClass") == "ff"
            && read_usb(&p, "bInterfaceSubClass") == "42"
            && read_usb(&p, "bInterfaceProtocol") == "01")
            || (MTP_VENDORS.contains(&vid) && read_usb(&p, "interface").contains("MTP"))
    })
}

#[cfg(target_os = "linux")]
fn sysfs_fallback(devices: &mut Vec<Device>, adb_installed: bool, root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for e in entries.flatten() {
        let dir = e.path();
        let vid = read_usb(&dir, "idVendor");
        if vid.is_empty() {
            continue;
        }
        let product = read_usb(&dir, "product");
        let apple = vid == "05ac"
            && ["iPad", "iPhone", "iPod"]
                .iter()
                .any(|p| product.starts_with(p));
        if !apple && !android_usb(&dir, &vid, &product) {
            continue;
        }
        let serial = read_usb(&dir, "serial").replace('-', "");
        let platform = if apple { "iOS" } else { "Android" };
        if let Some(existing) = devices.iter_mut().find(|d| {
            d.platform == platform
                && !d.id.starts_with("usb:")
                && (serial.is_empty()
                    || d.id.replace('-', "").eq_ignore_ascii_case(&serial)
                    || d.id.starts_with('?'))
        }) {
            if !serial.is_empty()
                && !existing.id.starts_with('?')
                && !product.is_empty()
                && (existing.name == "Android" || existing.name == "iPad o iPhone")
            {
                existing.name = product;
            }
            continue;
        }
        let hint = if apple {
            "Instala libimobiledevice y usbmuxd. Desbloquea el dispositivo y acepta «Confiar»."
        } else if !adb_installed {
            "Instala Android SDK Platform Tools (adb) y activa la depuración USB."
        } else {
            "Activa la depuración USB y autoriza este ordenador."
        };
        devices.push(Device {
            id: format!("usb:{}", e.file_name().to_string_lossy()),
            name: if product.is_empty() {
                platform.into()
            } else {
                product
            },
            platform: platform.into(),
            ready: false,
            hint: hint.into(),
        });
    }
}

pub fn scan() -> Vec<Device> {
    let adb = tool("adb");
    let mut devices = adb
        .as_ref()
        .and_then(|exe| run(exe, &["devices", "-l"], 2500))
        .map(|s| android_rows(&s))
        .unwrap_or_default();
    devices.extend(apple_devices());
    #[cfg(target_os = "linux")]
    sysfs_fallback(
        &mut devices,
        adb.is_some(),
        Path::new("/sys/bus/usb/devices"),
    );
    devices.sort_by(|a, b| b.ready.cmp(&a.ready).then(a.id.cmp(&b.id)));
    devices
}

pub struct AndroidTunnel {
    adb: PathBuf,
    id: String,
    remote: String,
}

impl Drop for AndroidTunnel {
    fn drop(&mut self) {
        let _ = run(
            &self.adb,
            &["-s", &self.id, "reverse", "--remove", &self.remote],
            1200,
        );
    }
}

fn valid_path(path: &str) -> bool {
    // adb shell assembles its final arguments into a shell command on the device.
    let Some(token) = path.strip_prefix("/#").or_else(|| path.strip_prefix('/')) else {
        return false;
    };
    (1..=256).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn connect_android(
    device: &Device,
    host_port: u16,
    path: &str,
) -> Result<AndroidTunnel, String> {
    if device.platform != "Android" || !device.ready || !serial_ok(&device.id) {
        return Err("Activa y autoriza la depuración USB en Android.".into());
    }
    if host_port == 0 || !valid_path(path) {
        return Err("El enlace de sesión no es válido.".into());
    }
    let adb = tool("adb").ok_or("Instala Android SDK Platform Tools (adb).")?;
    let id = &device.id;
    let remote = format!("tcp:{host_port}");
    run(&adb, &["-s", id, "reverse", "--no-rebind", &remote, &remote], 3500)
        .ok_or("No se pudo reservar el puerto USB. Desbloquea Android, revisa el permiso y vuelve a conectar.")?;
    let tunnel = AndroidTunnel {
        adb,
        id: id.clone(),
        remote,
    };
    let url = format!("http://127.0.0.1:{host_port}{path}");
    // -x merges remote stderr into stdout so Activity Manager errors are visible.
    let response = run(
        &tunnel.adb,
        &[
            "-s",
            id,
            "shell",
            "-x",
            "am",
            "start",
            "-a",
            "android.intent.action.VIEW",
            "-d",
            &url,
        ],
        5000,
    )
    .unwrap_or_default();
    if response.is_empty()
        || response.contains("Error")
        || response.contains("Exception")
        || response.contains("Permission Denial")
        || response.contains("not found")
    {
        return Err("No se pudo abrir el visor. Desbloquea Android y comprueba el navegador predeterminado.".into());
    }
    Ok(tunnel)
}

pub struct IosTunnel {
    pub port: u16,
    child: Child,
}

impl Drop for IosTunnel {
    fn drop(&mut self) {
        stop(&mut self.child);
    }
}

pub fn connect_ios(device: &Device) -> Result<IosTunnel, String> {
    if device.platform != "iOS" || !device.ready || !serial_ok(&device.id) {
        return Err("Desbloquea el iPad o iPhone y acepta «Confiar».".into());
    }
    let exe = tool("iproxy").ok_or("Instala iproxy (libusbmuxd).")?;
    let ip = Ipv4Addr::LOCALHOST;
    let port = TcpListener::bind((ip, 0))
        .and_then(|l| l.local_addr())
        .map_err(|e| e.to_string())?
        .port();
    let child = command(&exe)
        .args([
            "-u",
            &device.id,
            "-l",
            "-s",
            "127.0.0.1",
            &format!("{port}:39391"),
        ])
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar iproxy. {e}"))?;
    let mut tunnel = IosTunnel { port, child };
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
        if !matches!(tunnel.child.try_wait(), Ok(None)) {
            break;
        }
        // A connection probe would be delivered to the iOS app as an empty session.
        if matches!(TcpListener::bind((ip, port)), Err(e) if e.kind() == ErrorKind::AddrInUse) {
            return Ok(tunnel);
        }
    }
    Err("No se pudo iniciar el túnel USB. Comprueba iproxy y la conexión del dispositivo.".into())
}

/// Use only app folders advertised in the copy dialog. The user starts the
/// transfer explicitly. Only the Luma script is read back for verification.
pub fn send_ipad_viewer(device: &Device, swift: bool) -> Result<String, String> {
    use std::io::Write;
    if device.platform != "iOS" || !serial_ok(&device.id) {
        return Err("Conecta el iPad por USB, desbloquéalo y acepta Confiar.".into());
    }
    let afc =
        tool("afcclient").ok_or("Hace falta afcclient de libimobiledevice para copiar por USB.")?;
    let call = |app: &str, cmd: &[&str]| {
        let mut args = vec!["-u", device.id.as_str(), "--documents", app, "--"];
        args.extend_from_slice(cmd);
        run(&afc, &args, 7500).unwrap_or_default()
    };
    let info = |app: &str, path: &str| {
        serde_json::from_str::<serde_json::Value>(&call(app, &["info", path])).ok()
    };
    let directory =
        |app: &str, path: &str| info(app, path).is_some_and(|v| v["st_ifmt"] == "S_IFDIR");
    if !swift {
        // a-Shell mini runs the WebKit receiver and the USB listener locally.
        // Only check the designated script, never replace a file or set up autostart.
        let app = "AsheKube.app.a-Shell-mini";
        if !directory(app, "/Documents") {
            return Err("Abre a-Shell mini en el iPad desbloqueado y vuelve a intentarlo. Si aparece «Confiar», acéptalo.".into());
        }
        let path = "/Documents/luma.py";
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let local = dir.path().join("luma.py");
        let verify = dir.path().join("verify.py");
        let existing = info(app, path);
        let bad_file="Ya existe otro luma.py en a-Shell mini. Cámbiale el nombre en Archivos para conservarlo y vuelve a intentar la copia.";
        if let Some(ref v) = existing {
            if v["st_ifmt"] != "S_IFREG"
                || v["st_size"].as_u64() != Some(crate::ipad::SHELL.len() as u64)
            {
                return Err(bad_file.into());
            }
        } else {
            fs::write(&local, crate::ipad::SHELL).map_err(|e| e.to_string())?;
            call(
                app,
                &["put", local.to_str().ok_or("Ruta local no válida")?, path],
            );
        }
        let v = info(app, path).ok_or(
            "No se pudo confirmar la copia. Comprueba el cable y que el iPad esté desbloqueado.",
        )?;
        if v["st_ifmt"] != "S_IFREG"
            || v["st_size"].as_u64() != Some(crate::ipad::SHELL.len() as u64)
        {
            return Err("La copia USB no coincide. Comprueba el espacio libre en el iPad.".into());
        }
        call(
            app,
            &["get", path, verify.to_str().ok_or("Ruta local no válida")?],
        );
        if fs::read(&verify).is_ok_and(|bytes| bytes == crate::ipad::SHELL) {
            return Ok("Visor verificado en a-Shell mini. Puedes reutilizarlo cada vez que conectes el iPad por USB-C.".into());
        }
        return Err(if existing.is_some() {
            bad_file
        } else {
            "No se pudo verificar el visor copiado. Vuelve a intentarlo."
        }
        .into());
    }
    let playground = "com.apple.Playgrounds";
    let firefox = "org.mozilla.ios.Firefox";
    let (app, prefix, folder) = if directory(playground, "/Documents") {
        (playground, "/Documents/", "Swift Playground")
    } else if directory(firefox, "/Documents/Downloads") {
        (firefox, "/Documents/Downloads/", "Firefox → Downloads")
    } else if directory(firefox, "/Documents") {
        (firefox, "/Documents/", "Firefox")
    } else {
        return Err("iPadOS no ofrece una carpeta compartida en Swift Playground ni Firefox. Desbloquea el iPad y acepta Confiar o elige Descargar con QR.".into());
    };
    let mut project = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    project
        .write_all(crate::ipad::ZIP)
        .map_err(|e| e.to_string())?;
    project.flush().map_err(|e| e.to_string())?;
    let name = format!("Luma-{:08x}.zip", rand::random::<u32>());
    let destination = format!("{prefix}{name}");
    let local = project
        .path()
        .to_str()
        .ok_or("La ruta local no es válida.")?;
    // No -f: never replace an existing download.
    let report = call(app, &["put", local, &destination]);
    let copied = info(app, &destination).is_some_and(|v| {
        let n = &v["st_size"];
        v["st_ifmt"] == "S_IFREG"
            && n.as_u64()
                .or_else(|| n.as_str().and_then(|s| s.parse().ok()))
                == Some(crate::ipad::ZIP.len() as u64)
    });
    if !copied || report.contains("Error:") {
        return Err(
            "No se pudo confirmar la copia. Usa el QR del visor para transferir solo el proyecto."
                .into(),
        );
    }
    Ok(format!("Copia verificada. En Archivos → En mi iPad → {folder}, toca {name} para descomprimirlo y abre Luma.swiftpm."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_product_type() {
        assert_eq!(apple_model("iPad16,5"), "iPad Pro 13 pulgadas (M4)");
        assert_eq!(apple_model("iPad100,9"), "iPad100,9");
    }

    #[test]
    fn reads_usb_only_and_recognizes_state() {
        let data = "List of devices attached\r\n\
            ZY_12 device usb:1-1 product:panther model:Pixel_7 device:panther transport_id:1\n\
            A-3 unauthorized usb:1-2\n\
            B offline transport_id:3\n\
            ???????????? no permissions (missing udev rules)\n\
            192.168.1.3:5555 device product:test\n\
            adb-X._adb-tls-connect._tcp device model:Wireless\n\
            emulator-5554 device model:Emulator\n";
        let devices = android_rows(data);
        assert_eq!(devices.len(), 4);
        assert_eq!(devices[0].name, "Pixel 7");
        assert!(devices[0].ready);
        assert!(devices[1..].iter().all(|d| !d.ready));
    }

    #[test]
    fn rejects_shell_syntax_and_non_sessions() {
        for bad in [
            "",
            "/",
            "/#",
            "/x",
            "/#abc&whoami",
            "/aaaa;id",
            "/a b",
            "/a\n",
            "/$(date)",
            "//aa",
        ] {
            assert!(!valid_path(bad));
        }
        assert!(valid_path("/aF10"));
        assert!(valid_path("/#aF10"));
        assert!(!serial_ok("--help"));
        assert!(!serial_ok("usb:1"));
        assert!(serial_ok("00008030-0000000000000000"));
    }

    #[cfg(unix)]
    #[test]
    fn hung_child_is_terminated() {
        let start = Instant::now();
        assert!(run(Path::new("/bin/sleep"), &["5"], 60).is_none());
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
