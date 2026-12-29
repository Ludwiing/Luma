//! wlr-screencopy v2 over a private, reusable wl_shm buffer. v2 guarantees
//! shared memory, damage tracking and cursor composition without DMA-BUF.
use super::{encode, Config, Source};
use memmap2::{MmapOptions, MmapRaw};
use rustix::{
    event::{poll, PollFd, PollFlags, Timespec},
    fs::{fcntl_add_seals, ftruncate, memfd_create, MemfdFlags, SealFlags},
};
use std::{
    io::{self, Write},
    os::fd::AsFd,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use wayland_client::{
    delegate_noop,
    protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool},
    Connection, Dispatch, EventQueue, QueueHandle, WEnum,
};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1::{self as frame, ZwlrScreencopyFrameV1 as Frame},
    zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1 as Manager,
};

struct Screen {
    global: u32,
    output: wl_output::WlOutput,
    name: String,
    size: (i32, i32),
    orientation: wl_output::Transform,
}

impl Screen {
    // The screencopy buffer is in connector coordinates. Apply the output
    // inverse transform after per-frame Y inversion, before fitting the image.
    fn filter(&self) -> &'static str {
        use wl_output::Transform;
        match self.orientation {
            Transform::_90 => "transpose=clock,",
            Transform::_180 => "hflip,vflip,",
            Transform::_270 => "transpose=cclock,",
            Transform::Flipped => "hflip,",
            Transform::Flipped90 => "hflip,transpose=cclock,",
            Transform::Flipped180 => "vflip,",
            Transform::Flipped270 => "hflip,transpose=clock,",
            _ => "",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Format {
    width: u32,
    height: u32,
    stride: u32,
    kind: wl_shm::Format,
}

impl Format {
    fn ffmpeg(self) -> Result<&'static str, String> {
        use wl_shm::Format::*;
        match self.kind {
            Xrgb8888 | Argb8888 => Ok("bgr0"),
            Xbgr8888 | Abgr8888 => Ok("rgb0"),
            Xrgb2101010 | Argb2101010 => Ok("x2rgb10le"),
            Xbgr2101010 | Abgr2101010 => Ok("x2bgr10le"),
            _ => Err(format!("Formato Wayland no compatible. {:?}", self.kind)),
        }
    }
}

#[derive(Default)]
struct Response {
    format: Option<Format>,
    inverted: bool,
    failed: bool,
    ready: bool,
}

#[derive(Default)]
struct State {
    screens: Vec<Screen>,
    shm: Option<wl_shm::WlShm>,
    manager: Option<Manager>,
    response: Response,
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        use wl_registry::Event::*;
        match event {
            Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_shm" => state.shm = Some(registry.bind(name, 1, q, ())),
                "zwlr_screencopy_manager_v1" if version >= 2 => {
                    state.manager = Some(registry.bind(name, 2, q, ()));
                }
                "wl_output" if version >= 4 => state.screens.push(Screen {
                    global: name,
                    output: registry.bind(name, 4, q, ()),
                    name: String::new(),
                    size: (0, 0),
                    orientation: wl_output::Transform::Normal,
                }),
                _ => {}
            },
            GlobalRemove { name } => state.screens.retain(|s| s.global != name),
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, ()> for State {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(screen) = state.screens.iter_mut().find(|s| s.output == *output) else {
            return;
        };
        match event {
            wl_output::Event::Geometry {
                transform: WEnum::Value(transform),
                ..
            } => screen.orientation = transform,
            wl_output::Event::Name { name } => screen.name = name,
            wl_output::Event::Mode {
                width,
                height,
                flags: WEnum::Value(flags),
                ..
            } if flags.contains(wl_output::Mode::Current) => screen.size = (width, height),
            _ => {}
        }
    }
}

impl Dispatch<Frame, ()> for State {
    fn event(
        state: &mut Self,
        _: &Frame,
        event: frame::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let r = &mut state.response;
        match event {
            frame::Event::Buffer {
                format: WEnum::Value(kind),
                width,
                height,
                stride,
            } => {
                r.format = Some(Format {
                    width,
                    height,
                    stride,
                    kind,
                })
            }
            frame::Event::Flags {
                flags: WEnum::Value(flags),
            } => r.inverted = flags.contains(frame::Flags::YInvert),
            frame::Event::Ready { .. } => r.ready = true,
            frame::Event::Failed | frame::Event::Buffer { .. } => r.failed = true,
            _ => {}
        }
    }
}

delegate_noop!(State: ignore Manager);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_buffer::WlBuffer);

fn err(e: impl std::fmt::Display) -> String {
    format!("Error de Wayland. {e}")
}

fn connect() -> Result<(EventQueue<State>, State), String> {
    let conn = Connection::connect_to_env().map_err(err)?;
    let mut queue = conn.new_event_queue();
    let mut state = State::default();
    conn.display().get_registry(&queue.handle(), ());
    queue.roundtrip(&mut state).map_err(err)?;
    if state.manager.is_none() || state.shm.is_none() {
        return Err("Este compositor no habilita wlr-screencopy.".into());
    }
    queue.roundtrip(&mut state).map_err(err)?;
    state
        .screens
        .retain(|s| !s.name.is_empty() && s.size.0 > 0 && s.size.1 > 0);
    Ok((queue, state))
}

pub(super) fn sources() -> Result<Vec<Source>, String> {
    let (_, state) = connect()?;
    Ok(state
        .screens
        .into_iter()
        .map(|s| Source {
            id: format!("monitor:{}", s.name),
            label: format!("Pantalla {} · {}×{}", s.name, s.size.0, s.size.1),
        })
        .collect())
}

struct Buffer {
    raw: MmapRaw,
    wl: wl_buffer::WlBuffer,
    format: Format,
}

impl Buffer {
    fn new(format: Format, shm: &wl_shm::WlShm, q: &QueueHandle<State>) -> Result<Self, String> {
        let Format {
            width,
            height,
            stride,
            kind,
        } = format;
        format.ffmpeg()?;
        let length = stride as u64 * height as u64;
        if width == 0 || width > 16384 || height == 0 || stride < width * 4 || length > 512 << 20 {
            return Err("Tamaño de captura no compatible.".into());
        }
        let fd = memfd_create(
            "luma-frame",
            MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING,
        )
        .map_err(err)?;
        ftruncate(&fd, length).map_err(err)?;
        fcntl_add_seals(&fd, SealFlags::SHRINK | SealFlags::GROW | SealFlags::SEAL).map_err(err)?;
        let raw = MmapOptions::new().map_raw_read_only(&fd).map_err(err)?;
        let pool = shm.create_pool(fd.as_fd(), length as i32, q, ());
        let wl = pool.create_buffer(0, width as i32, height as i32, stride as i32, kind, q, ());
        pool.destroy();
        Ok(Self { raw, wl, format })
    }

    fn send(&self, inverted: bool, mut writer: impl Write) -> io::Result<()> {
        // SAFETY: the memfd has a sealed length. No references are created
        // until the compositor signals ready, and no new copy request is
        // issued before this method returns. Only this capture owns the fd.
        let bytes = unsafe { std::slice::from_raw_parts(self.raw.as_ptr(), self.raw.len()) };
        let width = self.format.width as usize * 4;
        let stride = self.format.stride as usize;
        if !inverted && stride == width {
            return writer.write_all(bytes);
        }
        let rows = bytes.chunks_exact(stride);
        if inverted {
            for row in rows.rev() {
                writer.write_all(&row[..width])?;
            }
        } else {
            for row in rows {
                writer.write_all(&row[..width])?;
            }
        }
        Ok(())
    }
}

struct Capture {
    queue: EventQueue<State>,
    state: State,
    output: wl_output::WlOutput,
    orientation: wl_output::Transform,
    buffer: Option<Buffer>,
}

impl Capture {
    fn next(&mut self, stop: &AtomicBool) -> Result<bool, String> {
        let q = self.queue.handle();
        self.state.response = Response::default();
        let frame = self
            .state
            .manager
            .as_ref()
            .unwrap()
            .capture_output(1, &self.output, &q, ());
        let mut requested = false;
        let first = self.buffer.is_none();
        let start = Instant::now();
        loop {
            if stop.load(Ordering::Relaxed) {
                return Ok(false);
            }
            self.queue.dispatch_pending(&mut self.state).map_err(err)?;
            if self.state.response.failed
                || !self.state.screens.iter().any(|s| s.output == self.output)
            {
                return Err(
                    "Se perdió la salida seleccionada o el compositor denegó la captura.".into(),
                );
            }
            if self
                .state
                .screens
                .iter()
                .any(|s| s.output == self.output && s.orientation != self.orientation)
            {
                return Err("Cambió la orientación del monitor. Vuelve a conectar.".into());
            }
            if self.state.response.ready {
                frame.destroy();
                return Ok(true);
            }
            if let Some(format) = self.state.response.format.filter(|_| !requested) {
                if let Some(buffer) = &self.buffer {
                    if format != buffer.format {
                        return Err(
                            "Cambió la resolución de la pantalla. Vuelve a conectar.".into()
                        );
                    }
                    // Sleep in the compositor until the next change, not in a
                    // per-frame encoding loop when the desktop stays still.
                    frame.copy_with_damage(&buffer.wl);
                } else {
                    let buffer = Buffer::new(format, self.state.shm.as_ref().unwrap(), &q)?;
                    frame.copy(&buffer.wl); // unconditional first frame
                    self.buffer = Some(buffer);
                }
                requested = true;
            }
            if (!requested || first) && start.elapsed() > Duration::from_secs(5) {
                return Err("El compositor no entregó la imagen inicial.".into());
            }
            self.queue.flush().map_err(err)?;
            if let Some(guard) = self.queue.prepare_read() {
                let mut fds = [PollFd::new(&self.queue, PollFlags::IN)];
                let timeout = Timespec {
                    tv_sec: 0,
                    tv_nsec: 50_000_000,
                };
                match poll(&mut fds, Some(&timeout)) {
                    Ok(0) | Err(rustix::io::Errno::INTR) => continue,
                    Err(e) => return Err(err(e)),
                    Ok(_) => {
                        guard.read().map_err(err)?;
                    }
                }
            }
        }
    }
}

pub(super) fn capture(
    cfg: &Config,
    name: &str,
    stop: &AtomicBool,
    on_frame: impl FnMut(Vec<u8>),
) -> Result<(), String> {
    let (queue, state) = connect()?;
    let screen = state
        .screens
        .iter()
        .find(|s| s.name == name)
        .ok_or("La salida seleccionada ya no está activa.")?;
    let output = screen.output.clone();
    let orientation = screen.filter();
    let mut cap = Capture {
        queue,
        orientation: screen.orientation,
        state,
        output,
        buffer: None,
    };
    if !cap.next(stop)? {
        return Ok(());
    }
    let format = cap.buffer.as_ref().unwrap().format;
    let mut cmd = encode::ffmpeg();
    cmd.args(["-f", "rawvideo", "-pixel_format", format.ffmpeg()?])
        .arg("-video_size")
        .arg(format!("{}x{}", format.width, format.height))
        .arg("-framerate")
        .arg(cfg.fps.to_string())
        .args(["-i", "pipe:0"]);
    let interval = Duration::from_secs_f64(1.0 / cfg.fps as f64);
    encode::stream(
        cmd,
        cfg,
        orientation,
        stop,
        move |mut input, done| {
            let mut next = Instant::now();
            loop {
                while next > Instant::now() {
                    if done.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                    thread::sleep(
                        next.saturating_duration_since(Instant::now())
                            .min(Duration::from_millis(30)),
                    );
                }
                next = Instant::now() + interval;
                cap.buffer
                    .as_ref()
                    .unwrap()
                    .send(cap.state.response.inverted, &mut input)
                    .map_err(err)?;
                if !cap.next(done)? {
                    return Ok(());
                }
            }
        },
        on_frame,
    )
}
