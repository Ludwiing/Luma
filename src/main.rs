#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod capture;
mod ipad;
#[cfg(target_os = "macos")]
mod mac_display;
mod session;
mod ui;
mod usb;
mod virtual_screen;
#[cfg(windows)]
mod windows_display;

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode == "--doctor" {
        println!(
            "Luma · {} · {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        println!(
            "ADB {} · FFmpeg {}",
            usb::has_adb(),
            std::process::Command::new("ffmpeg")
                .arg("-version")
                .output()
                .is_ok_and(|r| r.status.success())
        );
        for src in virtual_screen::sources() {
            let detail = if src.id == virtual_screen::NIRI_LOGIN {
                " · requiere iniciar sesión en Niri + Luma"
            } else {
                ""
            };
            println!("{}  {}{detail}", src.id, src.label)
        }
        println!(
            "Interfaces de red privada disponibles  {}",
            session::networks().len()
        );
        for d in usb::scan() {
            println!("{} · {} · {}", d.platform, d.name, d.hint)
        }
        return;
    }
    if mode == "--demo" {
        let s = session::Session::start(session::Options {
            target: session::Target::Web(std::net::Ipv4Addr::LOCALHOST),
            source: "demo".into(),
            limit: 1920,
            rate: 0,
            quality: 88,
        });
        let stop = s.stop.clone();
        let _ = ctrlc::set_handler(move || stop.store(true, std::sync::atomic::Ordering::Release));
        let mut shown = false;
        loop {
            match s.state() {
                session::State::Pairing(url) if !shown => {
                    println!("{url}");
                    shown = true;
                }
                session::State::Finished(r) => {
                    if let Err(e) = r {
                        eprintln!("{e}")
                    }
                    break;
                }
                _ => {}
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        return;
    }
    if let Err(err) = ui::run() {
        eprintln!("Luma no pudo abrir la ventana. {err}")
    }
}
