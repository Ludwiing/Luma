//! Distributes the Swift Playground source bundle. The optional local server
//! can only serve this fixed ZIP. It has no access to the screen or USB APIs.
use rand::{rngs::OsRng, RngCore};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
pub const ZIP: &[u8] = include_bytes!("../iPad/Luma-iPad.zip");
pub const SHELL: &[u8] = include_bytes!("../iPad/luma.py");
pub const SHELL_STORE: &str = "https://apps.apple.com/app/id1543537943";
pub const STORE: &str = "https://apps.apple.com/app/id908519492";
pub struct Download {
    pub url: String,
    pub until: Instant,
    closing: Arc<AtomicBool>,
}
impl Download {
    pub fn new(ip: Ipv4Addr) -> Result<Self, String> {
        if !(ip.is_private() || ip.is_link_local() || ip.is_loopback()) {
            return Err("Elige una red privada.".into());
        }
        let server = TcpListener::bind((ip, 0)).map_err(|e| e.to_string())?;
        server.set_nonblocking(true).map_err(|e| e.to_string())?;
        let addr = server.local_addr().map_err(|e| e.to_string())?;
        let mut code = [0; 16];
        OsRng.fill_bytes(&mut code);
        let secret = code.iter().map(|b| format!("{b:02x}")).collect::<String>();
        let path = format!("/{secret}/Luma-iPad.zip");
        let url = format!("http://{addr}{path}");
        let until = Instant::now() + Duration::from_secs(180);
        let closing = Arc::new(AtomicBool::new(false));
        let stop = closing.clone();
        thread::spawn(move || {
            while !stop.load(Ordering::Acquire) && Instant::now() < until {
                match server.accept() {
                    Ok((s, remote))
                        if remote.ip().is_loopback()
                            || matches!(remote.ip(),std::net::IpAddr::V4(ip) if ip.is_private()||ip.is_link_local()) =>
                    {
                        let _ = serve(s, &path, &stop, until);
                    }
                    Ok(_) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(40))
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            url,
            until,
            closing,
        })
    }
}
impl Drop for Download {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Release)
    }
}
fn serve(
    mut socket: TcpStream,
    path: &str,
    stop: &AtomicBool,
    until: Instant,
) -> std::io::Result<()> {
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_millis(800)))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut r = BufReader::new((&socket).take(8192));
    let mut line = String::new();
    r.read_line(&mut line)?;
    let get = line.trim_end() == format!("GET {path} HTTP/1.1")
        || line.trim_end() == format!("GET {path} HTTP/1.0");
    let head = line.trim_end() == format!("HEAD {path} HTTP/1.1");
    let limit = Instant::now() + Duration::from_secs(2);
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 || Instant::now() >= limit {
            return Ok(());
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
    }
    if stop.load(Ordering::Acquire) || Instant::now() >= until || !(get || head) {
        return socket.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
    }
    write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"Luma-iPad.zip\"\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",ZIP.len())?;
    if get {
        socket.write_all(ZIP)?
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn download_only_serves_the_viewer_and_can_be_revoked() {
        let server = Download::new(Ipv4Addr::LOCALHOST).unwrap();
        let (addr, path) = server
            .url
            .strip_prefix("http://")
            .unwrap()
            .split_once('/')
            .unwrap();
        let request = |p: &str| {
            let mut socket = TcpStream::connect(addr).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            write!(socket, "GET /{p} HTTP/1.1\r\nHost: {addr}\r\n\r\n").unwrap();
            let mut bytes = vec![];
            socket.read_to_end(&mut bytes).unwrap();
            bytes
        };
        assert!(request("live").starts_with(b"HTTP/1.1 404"));
        let data = request(path);
        assert!(data.starts_with(b"HTTP/1.1 200"));
        assert!(data.ends_with(ZIP));
        assert!(ZIP.starts_with(b"PK"));
        let addr = addr.to_owned();
        drop(server);
        thread::sleep(Duration::from_millis(130));
        assert!(TcpStream::connect(addr).is_err());
    }
}
