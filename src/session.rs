//! A short-lived, single-viewer session. No network listener exists before Connect.
//! Backpressure is enforced by decode acknowledgements, not by filling the socket.
use crate::{
    capture::{self, Config},
    usb::{self, Device},
    virtual_screen,
};
use rand::{rngs::OsRng, RngCore};
use std::{
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tungstenite::{
    handshake::server::{ErrorResponse, Request, Response},
    protocol::WebSocketConfig,
    Message, WebSocket,
};
type Result<T> = std::result::Result<T, String>;
const POLL: Duration = Duration::from_millis(80);
const VIEWER: &str = include_str!("../assets/viewer.html");
const LOST: &str = "Se cerró la conexión con el dispositivo.";
pub fn networks() -> Vec<Ipv4Addr> {
    let default = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .ok()
        .and_then(|u| {
            // A UDP connect chooses a route without transmitting any datagrams.
            u.connect(("192.0.2.1", 9)).ok()?;
            Some(u.local_addr().ok()?.ip())
        });
    let mut addrs: Vec<_> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| match a.ip() {
            std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => Some(ip),
            _ => None,
        })
        .collect();
    addrs.sort_by_key(|ip| (Some(std::net::IpAddr::V4(*ip)) != default, *ip));
    addrs.dedup();
    addrs
}

#[derive(Clone, Debug)]
pub enum Target {
    Usb(Device),
    Web(Ipv4Addr),
}
#[derive(Clone, Debug)]
pub struct Options {
    pub target: Target,
    pub source: String,
    pub limit: u32,
    pub rate: u32,
    pub quality: u8,
}
#[derive(Clone, Debug)]
pub enum State {
    Preparing(String),
    Pairing(String),
    Live {
        device: String,
        w: u32,
        h: u32,
        rate: u32,
        fps: f32,
        mbps: f32,
    },
    Finished(Result<()>),
}
type Shared = Arc<Mutex<State>>;
pub struct Session {
    pub stop: Arc<AtomicBool>,
    state: Shared,
    worker: Option<JoinHandle<()>>,
}
impl Session {
    pub fn start(options: Options) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let state = Arc::new(Mutex::new(State::Preparing("Preparando conexión…".into())));
        let (cancel, shared) = (stop.clone(), state.clone());
        let worker = thread::spawn(move || {
            let result = run(options, &cancel, &shared);
            *shared.lock().unwrap() = State::Finished(if cancel.swap(true, Ordering::AcqRel) {
                Ok(())
            } else {
                result
            });
        });
        Self {
            stop,
            state,
            worker: Some(worker),
        }
    }
    pub fn state(&self) -> State {
        let s = self.state.lock().unwrap().clone();
        if !matches!(s, State::Finished(_)) && self.worker.as_ref().is_some_and(|w| w.is_finished())
        {
            return State::Finished(Err("El proceso de conexión se interrumpió.".into()));
        }
        s
    }
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release);
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[derive(Debug)]
struct Screen {
    w: u32,
    h: u32,
    hz: u32,
    name: String,
}
impl Screen {
    fn parse(hello: &str) -> Option<Self> {
        let mut p = hello.split_ascii_whitespace();
        if p.next()? != "LUMA/1" {
            return None;
        }
        let w = p.next()?.parse().ok()?;
        let h = p.next()?.parse().ok()?;
        let hz = p.next()?.parse().ok()?;
        if !(128..=16384).contains(&w)
            || !(128..=16384).contains(&h)
            || !(1..=500).contains(&hz)
            || w > h * 8
            || h > w * 8
        {
            return None;
        }
        let name = match p.next() {
            Some("iPad") => "iPad",
            Some("iPhone") => "iPhone",
            Some("Android") => "Android",
            Some("Mac") => "Mac",
            _ => "Visor web",
        }
        .into();
        Some(Self { w, h, hz, name })
    }
    fn config(&self, opt: &Options) -> Config {
        let cap = if opt.limit == 0 { 3840 } else { opt.limit };
        let scale = (cap as f64 / self.w.max(self.h) as f64)
            .min((8_300_000. / (self.w as f64 * self.h as f64)).sqrt())
            .min(1.);
        let dim = |v| (((v as f64 * scale).round() as u32).max(64)) & !1;
        Config {
            source: opt.source.clone(),
            width: dim(self.w),
            height: dim(self.h),
            fps: self
                .hz
                .clamp(1, 120)
                .min(if opt.rate == 0 { 120 } else { opt.rate }),
            quality: opt.quality,
        }
    }
}
enum Peer {
    Web(Box<WebSocket<TcpStream>>),
    Ios(TcpStream),
}
impl Peer {
    fn tcp(&self) -> &TcpStream {
        match self {
            Self::Ios(s) => s,
            Self::Web(ws) => ws.get_ref(),
        }
    }
    fn send(&mut self, frame: Vec<u8>) -> Result<()> {
        match self {
            Self::Web(s) => s.send(Message::Binary(frame)).map_err(|_| LOST.into()),
            Self::Ios(s) => s
                .write_all(&(frame.len() as u32).to_be_bytes())
                .and_then(|_| s.write_all(&frame))
                .map_err(|_| LOST.into()),
        }
    }
    fn ack(&mut self) -> Result<bool> {
        let status = match self {
            Self::Ios(s) => {
                let mut b = [0];
                s.read_exact(&mut b).map(|_| b[0] == 1)
            }
            Self::Web(ws) => match ws.read() {
                Ok(Message::Text(s)) => Ok(s == "1"),
                Ok(Message::Ping(_) | Message::Pong(_)) => {
                    let _ = ws.flush();
                    return Ok(false);
                }
                Ok(Message::Close(_)) => {
                    let _ = ws.flush();
                    return Err(LOST.into());
                }
                Err(tungstenite::Error::Io(e)) => Err(e),
                _ => return Err(LOST.into()),
            },
        };
        match status {
            Ok(true) => Ok(true),
            Err(e) if timeout(&e) => Ok(false),
            _ => Err(LOST.into()),
        }
    }
}
fn timeout(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
    )
}
fn setup(s: &TcpStream) -> io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_millis(1200)))?;
    s.set_write_timeout(Some(Duration::from_secs(2)))
}
fn ios_hello(mut sock: TcpStream) -> Option<(Peer, Screen)> {
    setup(&sock).ok()?;
    let mut greeting = [0u8; 96];
    let mut n = 0;
    let until = Instant::now() + Duration::from_millis(1250);
    while n < greeting.len() && Instant::now() < until {
        let received = sock.read(&mut greeting[n..]).ok()?;
        if received == 0 {
            return None;
        }
        n += received;
        if greeting[n - 1] == b'\n' {
            let text = std::str::from_utf8(&greeting[..n - 1]).ok()?;
            if text.contains('\n') {
                return None;
            }
            return Some((Peer::Ios(sock), Screen::parse(text)?));
        }
    }
    None
}
fn web_hello(mut sock: TcpStream, token: &str) -> Option<(Peer, Screen)> {
    setup(&sock).ok()?;
    let addr = sock.local_addr().ok()?.to_string();
    let mut head = [0u8; 8192];
    let until = Instant::now() + Duration::from_millis(1250);
    let n = loop {
        let n = sock.peek(&mut head).ok()?;
        if n == 0 || Instant::now() > until {
            return None;
        }
        if head[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            break n;
        }
        if n == head.len() {
            return None;
        }
        thread::sleep(Duration::from_millis(4));
    };
    if !head[..n].starts_with(b"GET /live ") {
        sock.read_exact(&mut head[..n]).ok()?;
        if head[..n].starts_with(b"GET / ") {
            write!(sock,"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src blob: data:; connect-src ws://{addr}; frame-ancestors 'none'; base-uri 'none'\r\nConnection: close\r\n\r\n{VIEWER}", VIEWER.len()).ok()?;
        } else {
            sock.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .ok()?;
        }
        return None;
    }
    let protocol = format!("luma-{token}");
    let config = WebSocketConfig {
        max_message_size: Some(128),
        max_frame_size: Some(128),
        ..Default::default()
    };
    #[allow(clippy::result_large_err)]
    let check = |req: &Request, mut resp: Response| {
        let header = |k: &str| {
            req.headers()
                .get(k)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
        };
        if req.uri().path() != "/live"
            || header("host") != addr
            || header("origin") != format!("http://{addr}")
            || header("sec-websocket-protocol") != protocol
        {
            let mut error = ErrorResponse::new(None);
            *error.status_mut() = tungstenite::http::StatusCode::FORBIDDEN;
            return Err(error);
        }
        resp.headers_mut()
            .insert("Sec-WebSocket-Protocol", protocol.parse().unwrap());
        Ok(resp)
    };
    let mut ws = tungstenite::accept_hdr_with_config(sock, check, Some(config)).ok()?;
    let screen = Screen::parse(ws.read().ok()?.to_text().ok()?)?;
    Some((Peer::Web(Box::new(ws)), screen))
}
fn run(opt: Options, stop: &Arc<AtomicBool>, state: &Shared) -> Result<()> {
    if opt.source == virtual_screen::NIRI_LOGIN {
        return Err(virtual_screen::LOGIN_HINT.into());
    }
    let set = |s| *state.lock().unwrap() = s;
    let mut android = None;
    let mut apple = None;
    let deadline = Instant::now() + Duration::from_secs(180);
    let expired = || -> Result<()> {
        if stop.load(Ordering::Acquire) {
            return Err("Cancelado".into());
        }
        if Instant::now() > deadline {
            return Err("El enlace caducó. Pulsa Conectar para generar otro.".into());
        }
        Ok(())
    };
    let (mut peer, mut screen) = match &opt.target {
        Target::Usb(device) if device.platform == "iOS" => {
            let tunnel = usb::connect_ios(device)?;
            let addr = (Ipv4Addr::LOCALHOST, tunnel.port).into();
            apple = Some(tunnel);
            set(State::Preparing("Abre Luma en tu iPad o iPhone".into()));
            loop {
                expired()?;
                if let Some(hello) = TcpStream::connect_timeout(&addr, Duration::from_millis(400))
                    .ok()
                    .and_then(ios_hello)
                {
                    break hello;
                }
                thread::sleep(Duration::from_millis(350));
            }
        }
        target => {
            let ip = match target {
                Target::Usb(_) => Ipv4Addr::LOCALHOST,
                Target::Web(ip) => *ip,
            };
            let listener = TcpListener::bind((ip, 0))
                .map_err(|e| format!("No se pudo abrir la conexión local. {e}"))?;
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            let addr = listener.local_addr().map_err(|e| e.to_string())?;
            let mut entropy = [0u8; 24];
            OsRng.fill_bytes(&mut entropy);
            let token = entropy
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>();
            if let Target::Usb(device) = target {
                set(State::Preparing("Abriendo el visor en Android…".into()));
                android = Some(usb::connect_android(
                    device,
                    addr.port(),
                    &format!("/#{token}"),
                )?);
            } else {
                set(State::Pairing(format!("http://{addr}/#{token}")))
            }
            loop {
                expired()?;
                match listener.accept() {
                    Ok((sock, remote))
                        if remote.ip().is_loopback()
                            || matches!(remote.ip(),std::net::IpAddr::V4(ip) if ip.is_private()||ip.is_link_local()) =>
                    {
                        if let Some(channel) = web_hello(sock, &token) {
                            break channel;
                        }
                    }
                    Ok(_) => {}
                    Err(e) if timeout(&e) => thread::sleep(Duration::from_millis(18)),
                    Err(e) => return Err(e.to_string()),
                }
            }
        }
    };
    if let Target::Usb(device) = &opt.target {
        screen.name.clone_from(&device.name)
    }
    let mut cfg = screen.config(&opt);
    peer.tcp()
        .set_read_timeout(Some(POLL))
        .map_err(|e| e.to_string())?;
    set(State::Preparing(
        if cfg.source == "portal-window" {
            "Elige una ventana en Linux"
        } else {
            "Preparando la pantalla…"
        }
        .into(),
    ));
    let _display = virtual_screen::configure(&mut cfg, stop)?;
    let current = Arc::new((Mutex::new(None), Condvar::new()));
    let slot = current.clone();
    let capture_stop = Arc::new(AtomicBool::new(false));
    let halt = capture_stop.clone();
    let config = cfg.clone();
    let encoder = thread::spawn(move || {
        capture::run(config, halt, move |frame| {
            *slot.0.lock().unwrap() = Some(frame);
            slot.1.notify_one();
        })
    });
    let mut frames = 0usize;
    let mut bytes = 0usize;
    let mut pending = 0;
    let mut started = false;
    let mut now = Instant::now();
    let mut last_ack = now;
    let mut actual = (cfg.width, cfg.height);
    let mut ping_at = Instant::now();
    let mut ping_sent = false;
    let mut scheduled = Instant::now();
    let period = Duration::from_secs_f64(1. / cfg.fps as f64);
    let outcome = (|| -> Result<()> {
        while !stop.load(Ordering::Acquire) && !encoder.is_finished() {
            if pending < 2 {
                let slot = current.0.lock().unwrap();
                let delay = if pending == 0 {
                    POLL
                } else {
                    Duration::from_millis(3)
                };
                let mut slot = current
                    .1
                    .wait_timeout_while(slot, delay, |s| s.is_none())
                    .unwrap()
                    .0;
                // Some sources deliver frames in bursts. Keep the latest complete
                // image, and never let a burst outrun the receiver's refresh rate.
                if slot.is_some() && scheduled > Instant::now() {
                    drop(slot);
                    let wait = scheduled.saturating_duration_since(Instant::now());
                    thread::sleep(wait.min(POLL));
                    if wait > POLL {
                        continue;
                    }
                    slot = current.0.lock().unwrap();
                }
                if let Some(frame) = slot.take() {
                    drop(slot);
                    if !started {
                        actual = jpeg_dimensions(&frame).unwrap_or(actual);
                    }
                    bytes += frame.len();
                    let t = Instant::now();
                    scheduled = if t.saturating_duration_since(scheduled) > period {
                        t + period
                    } else {
                        scheduled + period
                    };
                    peer.send(frame)?;
                    if pending == 0 {
                        last_ack = Instant::now();
                    }
                    pending += 1;
                }
            }
            if pending > 0 {
                // If the last frame is still being decoded, allow one newer frame in flight.
                if pending == 2 || last_ack.elapsed() > Duration::from_millis(12) {
                    if peer.ack()? {
                        pending -= 1;
                        frames += 1;
                        last_ack = Instant::now();
                        ping_sent = false;
                        ping_at = last_ack;
                        if !started {
                            started = true;
                            now = Instant::now();
                            set(State::Live {
                                device: screen.name.clone(),
                                w: actual.0,
                                h: actual.1,
                                rate: cfg.fps,
                                fps: 0.,
                                mbps: 0.,
                            });
                        }
                    } else if last_ack.elapsed() > Duration::from_secs(6) {
                        return Err("El visor dejó de responder.".into());
                    }
                }
            } else {
                // A suspended device can disconnect while a Wayland desktop is static.
                let mut b = [0];
                peer.tcp()
                    .set_nonblocking(true)
                    .map_err(|e| e.to_string())?;
                let result = peer.tcp().peek(&mut b);
                peer.tcp()
                    .set_nonblocking(false)
                    .map_err(|e| e.to_string())?;
                match result {
                    Err(e) if timeout(&e) => {}
                    Ok(0) | Err(_) => return Err(LOST.into()),
                    Ok(_) => {
                        peer.ack()?;
                        ping_sent = false;
                        ping_at = Instant::now();
                    }
                }
            }
            if let Peer::Web(ws) = &mut peer {
                if ping_at.elapsed() > Duration::from_secs(8) {
                    if ping_sent {
                        return Err(LOST.into());
                    }
                    ws.send(Message::Ping(Vec::new())).map_err(|_| LOST)?;
                    ping_sent = true;
                    ping_at = Instant::now();
                }
            }
            let elapsed = now.elapsed().as_secs_f32();
            if !started
                && elapsed
                    > (if matches!(cfg.source.as_str(), "extend" | "portal" | "portal-window") {
                        90.0
                    } else {
                        12.0
                    })
            {
                return Err(
                    "No se recibió imagen. Revisa el permiso de captura y la salida seleccionada."
                        .into(),
                );
            }
            if started && elapsed >= 1.0 {
                set(State::Live {
                    device: screen.name.clone(),
                    w: actual.0,
                    h: actual.1,
                    rate: cfg.fps,
                    fps: frames as f32 / elapsed,
                    mbps: bytes as f32 * 8. / elapsed / 1e6,
                });
                now = Instant::now();
                frames = 0;
                bytes = 0;
            }
        }
        Ok(())
    })();
    capture_stop.store(true, Ordering::Release);
    let capture_result = encoder
        .join()
        .map_err(|_| "Fallo del codificador.".to_owned())?;
    drop(peer);
    drop(apple);
    drop(android);
    if !stop.load(Ordering::Acquire) {
        capture_result?;
        match outcome {
            Err(e) if e == LOST && started => {}
            other => other?,
        }
    }
    Ok(())
}
fn jpeg_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if !data.starts_with(&[255, 216]) {
        return None;
    }
    let mut i = 2;
    while i + 9 < data.len() && data[i] == 255 {
        if (0xc0..=0xc3).contains(&data[i + 1]) {
            let get = |i: usize| u16::from_be_bytes([data[i], data[i + 1]]) as u32;
            return Some((get(i + 7), get(i + 5)));
        }
        let length = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if length < 2 {
            return None;
        }
        i += 2 + length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> Options {
        Options {
            source: "demo".into(),
            target: Target::Web(Ipv4Addr::LOCALHOST),
            rate: 0,
            limit: 0,
            quality: 90,
        }
    }
    #[test]
    fn login_guide_never_starts_a_transport() {
        let mut opt = settings();
        opt.source = virtual_screen::NIRI_LOGIN.into();
        let state = Arc::new(Mutex::new(State::Preparing(String::new())));
        let result = run(opt, &Arc::new(AtomicBool::new(false)), &state);
        assert_eq!(result, Err(virtual_screen::LOGIN_HINT.into()));
        assert!(matches!(&*state.lock().unwrap(), State::Preparing(s) if s.is_empty()));
    }
    #[test]
    fn negotiates_even_pixels_and_rate() {
        let mut options = settings();
        let tablet = Screen::parse("LUMA/1 2048 2732 120 iPad").unwrap();
        assert_eq!(tablet.name, "iPad");
        let cfg = tablet.config(&options);
        assert_eq!((cfg.width, cfg.height, cfg.fps), (2048, 2732, 120));
        options.limit = 1920;
        options.rate = 60;
        let cfg = tablet.config(&options);
        assert_eq!((cfg.width, cfg.height, cfg.fps), (1438, 1920, 60));
        let phone = Screen::parse("LUMA/1 1179 2556 30 Android")
            .unwrap()
            .config(&options);
        assert_eq!(phone.fps, 30);
        assert_eq!(phone.width % 2, 0);
        let big = Screen::parse("LUMA/1 8192 8192 240")
            .unwrap()
            .config(&settings());
        assert!(big.width * big.height <= 8_300_000);
        assert_eq!(big.fps, 120);
    }
    #[test]
    fn rejects_invalid_screen() {
        for text in [
            "",
            "LUMA/2 2048 1536 60",
            "LUMA/1 400 800 0",
            "LUMA/1 0 922 120",
            "LUMA/1 65535 720 60",
            "LUMA/1 128 4000 30",
            "LUMA/1 4 8 nan",
        ] {
            assert!(Screen::parse(text).is_none());
        }
    }
    #[test]
    fn ios_socket_handles_fragmented_hello_and_ack() {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = l.local_addr().unwrap();
        let rx = thread::spawn(move || {
            let mut sock = TcpStream::connect(addr).unwrap();
            sock.write_all(b"LUMA/1 1440 ").unwrap();
            thread::sleep(Duration::from_millis(5));
            sock.write_all(b"1080 60\n").unwrap();
            let mut packet = [0u8; 8];
            sock.read_exact(&mut packet).unwrap();
            assert_eq!(packet, [0, 0, 0, 4, 255, 216, 255, 217]);
            sock.write_all(&[1]).unwrap();
        });
        let (mut peer, screen) = ios_hello(l.accept().unwrap().0).unwrap();
        assert_eq!(screen.w, 1440);
        peer.send(vec![255, 216, 255, 217]).unwrap();
        assert!(peer.ack().unwrap());
        rx.join().unwrap();
    }
    #[test]
    fn cancelling_pairing_releases_port() {
        let s = Session::start(settings());
        let mut addr = None;
        for _ in 0..100 {
            if let State::Pairing(url) = s.state() {
                addr = Some(
                    url.strip_prefix("http://")
                        .unwrap()
                        .split('/')
                        .next()
                        .unwrap()
                        .to_string(),
                );
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        drop(s);
        assert!(TcpListener::bind(addr.unwrap()).is_ok());
    }
    #[test]
    #[ignore = "requires ffmpeg"]
    fn one_time_web_session_and_color_pattern() {
        use tungstenite::{client, client::IntoClientRequest};
        let session = Session::start(settings());
        let url = (0..100)
            .find_map(|_| {
                if let State::Pairing(url) = session.state() {
                    Some(url)
                } else {
                    thread::sleep(Duration::from_millis(10));
                    None
                }
            })
            .unwrap();
        let (origin, token) = url.split_once("/#").unwrap();
        let addr = origin.strip_prefix("http://").unwrap();
        let open = |origin: &str, token: &str| {
            let mut req = format!("ws://{addr}/live").into_client_request().unwrap();
            req.headers_mut().insert("Origin", origin.parse().unwrap());
            req.headers_mut().insert(
                "Sec-WebSocket-Protocol",
                format!("luma-{token}").parse().unwrap(),
            );
            let socket = TcpStream::connect(addr).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            client(req, socket).map_err(Box::new)
        };
        assert!(open(origin, "invalid").is_err());
        assert!(open("http://elsewhere.invalid", token).is_err());
        let (mut web, _) = open(origin, token).unwrap();
        web.send(Message::Text("LUMA/1 1280 720 60 Android".into()))
            .unwrap();
        let mut previous = Vec::new();
        for _ in 0..6 {
            let data = web.read().unwrap().into_data();
            assert_eq!(jpeg_dimensions(&data), Some((1280, 720)));
            assert_ne!(data, previous);
            previous = data;
            web.send(Message::Text("1".into())).unwrap();
        }
        assert!(TcpStream::connect(addr).is_err());
        web.close(None).unwrap();
        drop(session);
    }
}
