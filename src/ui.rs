use crate::{
    capture::Source,
    session::{networks, Options, Session, State, Target},
    usb::{self, Device},
    virtual_screen::{self, is_niri_extension, NIRI_HEADLESS, NIRI_LOGIN},
};
use eframe::egui::{self as eg, *};
use egui_phosphor::regular as i;
use std::{
    net::Ipv4Addr,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

const BG: Color32 = Color32::from_rgb(16, 17, 20);
const SURFACE: Color32 = Color32::from_rgb(24, 25, 30);
const STROKE: Color32 = Color32::from_rgb(46, 48, 55);
const BRIGHT: Color32 = Color32::from_rgb(245, 246, 249);
const MUTED: Color32 = Color32::from_rgb(167, 171, 184);
const QUIET: Color32 = Color32::from_rgb(141, 146, 158);
const LIME: Color32 = Color32::from_rgb(196, 248, 106);
const INK: Color32 = Color32::from_rgb(24, 34, 14);
const WARN: Color32 = Color32::from_rgb(255, 193, 120);
const CLEAN: Color32 = Color32::from_rgb(189, 177, 255);
const DIMS: &[(u32, &str, &str)] = &[
    (
        0,
        "Automática",
        "Se adapta al panel, hasta 3840 px y 8,3 MP.",
    ),
    (
        1280,
        "1280 px",
        "Menos tráfico. Ideal para comprobar la conexión.",
    ),
    (1920, "1920 px", "Texto claro sin exigir tanto a la red."),
    (
        2560,
        "2560 px",
        "Más detalle para paneles de alta densidad.",
    ),
    (3840, "3840 px", "Máximo detalle. Puede reducir la fluidez."),
];
const RATES: &[(u32, &str, &str)] = &[
    (
        0,
        "Automática",
        "Se adapta al visor, con un límite de 120 fps.",
    ),
    (30, "30 fps", "Reduce el consumo de energía y datos."),
    (60, "60 fps", "Recomendado para trabajo de escritorio."),
    (90, "90 fps", "Para pantallas de 90 Hz o más."),
    (
        120,
        "120 fps",
        "Requiere un panel rápido y suficiente ancho de banda.",
    ),
];
const QUALITY: &[(u32, &str, &str)] = &[
    (76, "Fluida", "Prioriza la velocidad de transmisión."),
    (
        89,
        "Alta",
        "Buen equilibrio para texto, gráficos y movimiento.",
    ),
    (
        98,
        "Máxima",
        "Reduce la compresión. Aumenta el uso de datos.",
    ),
];

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
enum Dialog {
    Source,
    Size,
    Rate,
    Quality,
    Help,
    Ipad,
    Device,
    Network,
    NiriLogin,
    Permission,
    Error,
}
fn source_index(sources: &[Source], id: &str) -> Option<usize> {
    // Retain extension across discovery refreshes, including a temporary
    // compositor timeout. Never substitute a physical screen.
    sources
        .iter()
        .position(|s| s.id == id || (is_niri_extension(id) && is_niri_extension(&s.id)))
}

struct Discovery {
    devices: Vec<Device>,
    ips: Vec<Ipv4Addr>,
    sources: Vec<Source>,
}
struct App {
    icon: TextureHandle,
    devices_img: TextureHandle,
    qr: Option<(String, TextureHandle)>,
    rx: mpsc::Receiver<Discovery>,
    devices: Vec<Device>,
    dev: usize,
    ips: Vec<Ipv4Addr>,
    ip: usize,
    sources: Vec<Source>,
    source: usize,
    res: usize,
    rate: usize,
    quality: usize,
    wifi: bool,
    dialog: Option<Dialog>,
    message: String,
    session: Option<Session>,
    copied: Option<Instant>,
    quit: Arc<AtomicBool>,
    start_time: Instant,
    preview: Option<String>,
    has_adb: bool,
    pick_source: Option<&'static str>,
    swift: bool,
    setup_qr: Option<(String, TextureHandle)>,
    download: Option<crate::ipad::Download>,
    copy_note: Option<Result<String, String>>,
    copy_task: Option<mpsc::Receiver<Result<String, String>>>,
}
pub fn run() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap();
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Luma")
            .with_app_id("com.luma.display")
            .with_icon(icon)
            .with_inner_size([960., 644.])
            .with_min_inner_size([740., 545.]),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Luma",
        opts,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}
fn font(sz: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(sz, FontFamily::Name("Bold".into()))
    } else {
        FontId::proportional(sz)
    }
}
fn label(p: &Painter, at: Pos2, anchor: Align2, s: &str, sz: f32, c: Color32, bold: bool) {
    p.text(at, anchor, s, font(sz, bold), c);
}
fn middle(p: &Painter, at: Pos2, s: &str, sz: f32, c: Color32, bold: bool) {
    label(p, at, Align2::CENTER_CENTER, s, sz, c, bold)
}
fn left(p: &Painter, at: Pos2, s: &str, sz: f32, c: Color32, bold: bool) {
    label(p, at, Align2::LEFT_CENTER, s, sz, c, bold)
}
fn boxy(p: &Painter, r: Rect, radius: u8, bg: Color32, stroke: Color32) {
    p.rect(
        r,
        radius,
        bg,
        Stroke::new(1_f32, stroke),
        StrokeKind::Inside,
    );
}
fn interaction(ui: &Ui, r: Rect, key: &str) -> Response {
    let resp = ui
        .interact(r, ui.make_persistent_id(key), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if resp.has_focus() {
        ui.painter().rect_stroke(
            r.expand(2.),
            10,
            Stroke::new(1_f32, CLEAN),
            StrokeKind::Outside,
        );
    }
    resp
}
fn shorten(p: &Painter, s: &str, width: f32, sz: f32, bold: bool) -> String {
    let mut text = s.to_string();
    if p.layout_no_wrap(text.clone(), font(sz, bold), BRIGHT)
        .size()
        .x
        > width
    {
        while !text.is_empty()
            && p.layout_no_wrap(text.clone(), font(sz, bold), BRIGHT)
                .size()
                .x
                > width - 14.
        {
            text.pop();
        }
        text.push('…');
    }
    text
}
fn pic(ctx: &Context, key: &str, data: &[u8]) -> TextureHandle {
    let img = image::load_from_memory(data).unwrap().to_rgba8();
    ctx.load_texture(
        key,
        ColorImage::from_rgba_unmultiplied([img.width() as _, img.height() as _], &img),
        TextureOptions::LINEAR,
    )
}
fn qr(ctx: &Context, url: &str) -> TextureHandle {
    let code = qrcode::QrCode::new(url.as_bytes()).unwrap();
    let w = code.width();
    let side = w + 8;
    let mut pixels = vec![Color32::WHITE; side * side];
    for y in 0..w {
        for x in 0..w {
            if code[(x, y)] == qrcode::Color::Dark {
                pixels[(y + 4) * side + x + 4] = Color32::BLACK;
            }
        }
    }
    ctx.load_texture(
        "Código de conexión",
        ColorImage {
            size: [side, side],
            pixels,
        },
        TextureOptions::NEAREST,
    )
}
fn image_at(ui: &Ui, tex: &TextureHandle, r: Rect, rad: u8) {
    Image::new(tex).corner_radius(rad).paint_at(ui, r);
}
impl App {
    fn new(ctx: &Context) -> Self {
        let mut f = FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);
        for (key, bytes) in [
            ("Medium", include_bytes!("../assets/Medium.ttf").as_slice()),
            ("Bold", include_bytes!("../assets/Bold.ttf").as_slice()),
        ] {
            f.font_data
                .insert(key.into(), FontData::from_static(bytes).into());
        }
        f.families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "Medium".into());
        f.families.insert(
            FontFamily::Name("Bold".into()),
            vec!["Bold".into(), "phosphor".into(), "Ubuntu-Light".into()],
        );
        ctx.set_fonts(f);
        let mut style = (*ctx.style()).clone();
        style.visuals = Visuals::dark();
        style.visuals.selection.bg_fill = LIME;
        style.visuals.selection.stroke.color = INK;
        style.spacing.item_spacing = vec2(0., 0.);
        ctx.set_style(style);
        let (tx, rx) = mpsc::channel();
        let quit = Arc::new(AtomicBool::new(false));
        let running = quit.clone();
        let signal = quit.clone();
        let _ = ctrlc::set_handler(move || signal.store(true, Ordering::SeqCst));
        let cc = ctx.clone();
        let preview = std::env::var("LUMA_PREVIEW").ok();
        if preview.is_none() {
            thread::spawn(move || {
                while !running.load(Ordering::Relaxed) {
                    let found = Discovery {
                        sources: virtual_screen::sources(),
                        ips: networks(),
                        devices: usb::scan(),
                    };
                    if tx.send(found).is_err() {
                        break;
                    }
                    cc.request_repaint();
                    thread::sleep(Duration::from_millis(2300));
                }
            });
        }
        let sources = virtual_screen::sources();
        let extending = sources.first().is_some_and(|s| is_niri_extension(&s.id));
        Self {
            icon: pic(ctx, "Luma", include_bytes!("../assets/icon.png")),
            devices_img: pic(ctx, "Dispositivos", include_bytes!("../assets/devices.png")),
            qr: None,
            rx,
            devices: vec![],
            dev: 0,
            ips: networks(),
            ip: 0,
            sources,
            source: 0,
            res: if extending { 2 } else { 0 },
            rate: if extending { 2 } else { 0 },
            quality: 1,
            wifi: false,
            dialog: std::env::args()
                .any(|arg| arg == "--ipad")
                .then_some(Dialog::Ipad),
            pick_source: match std::env::args().nth(1).as_deref() {
                Some("--ventana-ipad") => Some("portal-window"),
                Some("--extender-ipad") => Some(NIRI_HEADLESS),
                _ => None,
            },
            swift: false,
            setup_qr: None,
            download: None,
            copy_task: None,
            copy_note: None,
            message: String::new(),
            session: None,
            copied: None,
            quit,
            start_time: Instant::now(),
            preview,
            has_adb: usb::has_adb(),
        }
    }
    fn update_devices(&mut self) {
        while let Ok(data) = self.rx.try_recv() {
            if self.session.is_some() {
                continue;
            }
            self.dev = self
                .devices
                .get(self.dev)
                .and_then(|d| data.devices.iter().position(|o| o.id == d.id))
                .or_else(|| data.devices.iter().position(|o| o.ready))
                .unwrap_or(0);
            self.ip = self
                .ips
                .get(self.ip)
                .and_then(|d| data.ips.iter().position(|o| o == d))
                .unwrap_or(0);
            let selected = &self.sources[self.source].id;
            // Never change a missing selected source silently into another monitor.
            self.source = source_index(&data.sources, selected).unwrap_or_else(|| {
                data.sources
                    .iter()
                    .position(|s| s.id == "demo")
                    .unwrap_or(0)
            });
            self.devices = data.devices;
            self.ips = data.ips;
            self.sources = data.sources;
            // Explicit one-shot launcher. Never start another source and never
            // select a window for the user. The desktop portal does the picking.
            let Some(requested) = self.pick_source.take() else {
                continue;
            };
            let Some(index) = source_index(&self.sources, requested) else {
                self.error(if requested == NIRI_HEADLESS {
                    virtual_screen::LOGIN_HINT
                } else {
                    "El selector de ventanas no está disponible en esta sesión."
                });
                continue;
            };
            self.source = index;
            self.res = 2;
            self.rate = 2;
            if self.needs_niri_login() {
                self.dialog = Some(Dialog::NiriLogin);
                continue;
            }
            if self.session.is_none()
                && self.dialog.is_none()
                && !self.wifi
                && self.devices.len() == 1
                && self.devices[0].ready
                && self.devices[0].platform == "iOS"
                && self.devices[0].name.starts_with("iPad")
            {
                self.connect(false);
            }
        }
    }
    fn needs_niri_login(&self) -> bool {
        self.sources[self.source].id == NIRI_LOGIN
    }
    fn error(&mut self, msg: &str) {
        self.message = msg.to_owned();
        self.dialog = Some(Dialog::Error)
    }
    fn connect(&mut self, approved: bool) {
        if let Some(s) = &self.session {
            s.cancel();
            return;
        }
        if self.needs_niri_login() {
            self.dialog = Some(Dialog::NiriLogin);
            return;
        }
        let target = if self.wifi {
            if let Some(ip) = self.ips.get(self.ip) {
                Target::Web(*ip)
            } else {
                self.error("No se detecta una red IPv4 privada. Conecta ambos dispositivos a la misma red y vuelve a intentarlo.");
                return;
            }
        } else if let Some(d) = self.devices.get(self.dev) {
            if !d.ready {
                self.error(&d.hint.clone());
                return;
            }
            Target::Usb(d.clone())
        } else {
            self.dialog = Some(Dialog::Help);
            return;
        };
        let source = self.sources[self.source].id.clone();
        if cfg!(target_os = "linux")
            && source == "virtual"
            && !approved
            && !std::path::Path::new("/sys/module/vkms").exists()
        {
            self.dialog = Some(Dialog::Permission);
            return;
        }
        self.dialog = None;
        self.qr = None;
        self.session = Some(Session::start(Options {
            target,
            source,
            limit: DIMS[self.res].0,
            rate: RATES[self.rate].0,
            quality: QUALITY[self.quality].0 as u8,
        }));
    }
    fn source_label(&self) -> String {
        let src = &self.sources[self.source];
        if src.id.starts_with("monitor:") {
            format!(
                "Duplicar {}",
                src.label
                    .trim_start_matches("Pantalla ")
                    .split(" · ")
                    .next()
                    .unwrap_or("pantalla")
            )
        } else {
            src.label.clone()
        }
    }
    fn header(&mut self, ui: &Ui, r: Rect, state: &Option<State>) {
        let p = ui.painter();
        let y = r.center().y;
        image_at(
            ui,
            &self.icon,
            Rect::from_center_size(pos2(r.left() + 18., y), Vec2::splat(36.)),
            10,
        );
        left(p, pos2(r.left() + 48., y - 1.), "Luma", 25., BRIGHT, true);
        let h = Rect::from_center_size(pos2(r.right() - 45., y), vec2(90., 36.));
        let resp = interaction(ui, h, "ayuda");
        boxy(
            p,
            h,
            10,
            if resp.hovered() { STROKE } else { SURFACE },
            STROKE,
        );
        middle(p, pos2(h.left() + 21., y), i::QUESTION, 19., BRIGHT, false);
        left(p, pos2(h.left() + 37., y), "Guía", 14., BRIGHT, true);
        if resp.clicked() {
            self.dialog = Some(Dialog::Help);
        }
        let mut status_end = h.left();
        if state.is_none() {
            let b = Rect::from_min_size(h.min - vec2(160., 0.), vec2(149., 36.));
            let resp = interaction(ui, b, "ipad-assistant");
            boxy(
                p,
                b,
                10,
                if resp.hovered() { STROKE } else { SURFACE },
                STROKE,
            );
            middle(
                p,
                b.center(),
                &format!("{}  Preparar iPad", i::DEVICE_TABLET),
                14.,
                CLEAN,
                true,
            );
            if resp.clicked() {
                self.dialog = Some(Dialog::Ipad);
            }
            status_end = b.left();
        }
        let (txt, col) = match state {
            Some(State::Live { .. }) => ("En directo", LIME),
            Some(_) => ("Conectando", CLEAN),
            _ => ("En espera", MUTED),
        };
        let w = p.layout_no_wrap(txt.into(), font(14., false), col).size().x;
        label(
            p,
            pos2(status_end - 25., y),
            Align2::RIGHT_CENTER,
            txt,
            14.,
            col,
            false,
        );
        p.circle_filled(pos2(status_end - 37. - w, y), 3.6, col);
    }
    fn stage(&mut self, ui: &Ui, r: Rect, state: &Option<State>) {
        let p = ui.painter();
        let center = r.center();
        let x = center.x;
        boxy(p, r, 21, SURFACE, STROKE);

        let dev = self.devices.get(self.dev).cloned();
        let pair = matches!(state, Some(State::Pairing(_)));
        let grid = Rect::from_min_max(
            r.min + vec2(11., 10.),
            pos2(r.right() - 11., r.top() + r.height() * 0.61),
        );
        if pair {
            for gy in 0..(grid.height() / 19.) as usize {
                for gx in 0..(grid.width() / 19.) as usize {
                    let pos = grid.min + vec2(11. + gx as f32 * 19., 11. + gy as f32 * 19.);
                    let intensity = (1. - ((pos - grid.center()) / (grid.size() * 0.67)).length())
                        .clamp(0., 1.);
                    p.circle_filled(pos, 0.85, Color32::from_white_alpha((intensity * 41.) as _));
                }
            }
        }
        let (title, detail, link) = match state {
            Some(State::Pairing(url)) => {
                if self.qr.as_ref().is_none_or(|(old, _)| old != url) {
                    self.qr = Some((url.clone(), qr(ui.ctx(), url)))
                }
                let tex = &self.qr.as_ref().unwrap().1;
                let module_px = tex.size()[0] as f32;
                let scale = ui.ctx().pixels_per_point();
                let side = module_px
                    * ((r.height() * 0.51).min(r.width() * 0.7) * scale / module_px).floor()
                    / scale;
                let area =
                    Rect::from_center_size(pos2(x, r.top() + r.height() * 0.32), Vec2::splat(side));
                p.rect_filled(area.expand(7.), 12, Color32::WHITE);
                image_at(ui, tex, area, 0);
                let copied = self.copied.is_some_and(|v| v.elapsed().as_secs() < 2);
                ("Escanea el código QR".into(),"Abre la cámara del dispositivo en la misma red.\nEl enlace caduca en tres minutos.".into(),if copied{"Enlace copiado"}else{"Copiar enlace"})
            }
            Some(State::Preparing(s)) => (
                s.clone(),
                if s.starts_with("Elige una ventana") {
                    "Elige la aplicación en el selector del sistema.\nSe compartirá solo esa ventana.".into()
                } else if s.starts_with("Abre Luma")
                    && dev.as_ref().is_some_and(|d| d.name.starts_with("iPad"))
                {
                    "Inicia el visor en a-Shell mini.\npython3 ~/Documents/luma.py".into()
                } else {
                    "Mantén el dispositivo desbloqueado.\nSi aparece un aviso, revisa los permisos."
                        .into()
                },
                "",
            ),
            Some(State::Live {
                device, w, h, rate, ..
            }) => (
                device.clone(),
                if self.sources[self.source].id == NIRI_HEADLESS {
                    format!("{w} × {h} px   ·   Hasta {rate} fps\nArrastra una ventana hacia la derecha.")
                } else {
                    format!("{w} × {h} px   ·   Hasta {rate} fps")
                },
                "",
            ),
            _ if self.wifi => (
                "Conexión por Wi-Fi".into(),
                "Pulsa Conectar y escanea el código QR\ncon tu tableta o teléfono.".into(),
                "Elegir red",
            ),
            _ if dev.is_some() => {
                let d = dev.as_ref().unwrap();
                (
                    d.name.clone(),
                    if d.ready && d.name.starts_with("iPad") && d.platform == "iOS" {
                        "En a-Shell mini ejecuta el visor USB.\npython3 ~/Documents/luma.py".into()
                    } else if d.ready && d.platform == "iOS" {
                        "Abre el visor Luma en el dispositivo.".into()
                    } else if d.ready {
                        format!("{}   ·   Listo para conectar por USB", d.platform)
                    } else {
                        shorten(p, &d.hint, r.width() - 40., 14., false)
                    },
                    if self.devices.len() > 1 {
                        "Cambiar dispositivo"
                    } else if d.platform == "iOS" && !d.name.starts_with("iPhone") {
                        "Preparar iPad"
                    } else if !d.ready || d.platform == "iOS" {
                        "Ver instrucciones"
                    } else {
                        ""
                    },
                )
            }
            _ => (
                "Conecta tu dispositivo".into(),
                "Usa un cable USB-C de datos y desbloquea\ntu tableta o teléfono.".into(),
                "Cómo configurar el USB",
            ),
        };
        if !pair {
            let dw = (r.width() * 0.94).min(r.height() * 0.96);
            let diagram = Rect::from_center_size(
                pos2(x, r.top() + r.height() * 0.32),
                vec2(dw, dw * 430. / 700.),
            );
            image_at(ui, &self.devices_img, diagram, 0);
            if self.wifi {
                let c = diagram.min + diagram.size() * vec2(345. / 700., 369. / 430.);
                p.circle_filled(c, dw * 0.036, Color32::from_rgb(26, 39, 26));
                p.circle_stroke(c, dw * 0.035, Stroke::new(1_f32, LIME));
                middle(p, c, i::WIFI_HIGH, dw * 0.048, LIME, false);
            }
        }
        let y = r.top() + r.height() * 0.654;
        let fs = if title.chars().count() > 27 {
            17.
        } else if r.width() < 380. {
            21.
        } else {
            25.
        };
        let title = shorten(p, &title, r.width() - 30., fs, true);
        middle(p, pos2(x, y), &title, fs, BRIGHT, true);
        for (j, line) in detail.lines().enumerate() {
            middle(
                p,
                pos2(x, y + 36. + j as f32 * 21.),
                line,
                14.5,
                MUTED,
                false,
            )
        }
        let bottom = r.bottom() - r.height() * 0.097;
        if !link.is_empty() {
            let b = Rect::from_center_size(pos2(x, bottom), vec2(232., 39.));
            let resp = interaction(ui, b, "enlace");
            if resp.hovered() {
                p.rect_filled(b, 10, STROKE);
            }
            let symbol = if pair {
                i::COPY_SIMPLE
            } else if self.wifi {
                i::WIFI_HIGH
            } else if dev.is_some() {
                i::DEVICES
            } else {
                i::INFO
            };
            let text = format!("{symbol}  {link}");
            middle(
                p,
                b.center(),
                &text,
                14.,
                if resp.hovered() { BRIGHT } else { CLEAN },
                true,
            );
            if resp.clicked() {
                if let Some(State::Pairing(url)) = state {
                    ui.ctx().copy_text(url.clone());
                    self.copied = Some(Instant::now())
                } else {
                    self.dialog = Some(if self.wifi {
                        Dialog::Network
                    } else if self.devices.len() > 1 {
                        Dialog::Device
                    } else if link == "Preparar iPad" {
                        Dialog::Ipad
                    } else {
                        Dialog::Help
                    })
                }
            }
        } else if let Some(State::Live { fps, mbps, .. }) = state {
            let status = if *fps == 0.0 && *mbps == 0.0 {
                "Pantalla activa".into()
            } else {
                format!("{fps:.0} fps    ·    {mbps:.1} Mb/s")
            };
            middle(p, pos2(x, bottom), &status, 16., LIME, true);
        } else if state.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        } else if dev.is_some() {
            middle(
                p,
                pos2(x, bottom),
                &format!("{}  USB", i::CHECK_CIRCLE),
                14.,
                LIME,
                true,
            );
        }
    }
    fn settings(&mut self, ui: &Ui, r: Rect, state: &Option<State>) {
        let p = ui.painter();
        let busy = state.is_some();
        let x = r.left();
        let y = r.top();
        let w = r.width();
        left(p, pos2(x, y + 17.), "Conexión", 20., BRIGHT, true);
        let segmented = Rect::from_min_size(pos2(x, y + 46.), vec2(w, 52.));
        boxy(p, segmented, 13, SURFACE, STROKE);
        for (a, t, icon) in [(false, "USB-C", i::USB), (true, "Wi-Fi", i::WIFI_HIGH)] {
            let offset = if a { w * 0.5 - 4. } else { 0. };
            let b = Rect::from_min_size(
                segmented.min + vec2(4. + offset, 4.),
                vec2(w * 0.5 - 4., 44.),
            );
            let resp = (!busy).then(|| interaction(ui, b, t));
            if resp.as_ref().is_some_and(|s| s.clicked()) {
                self.wifi = a;
            }
            let on = a == self.wifi;
            let c = if on { BRIGHT } else { MUTED };
            if on {
                boxy(
                    p,
                    b,
                    10,
                    Color32::from_rgb(47, 49, 56),
                    Color32::from_rgb(61, 63, 69),
                )
            } else if resp.is_some_and(|r| r.hovered()) {
                p.rect_filled(b, 10, Color32::from_rgb(32, 33, 40));
            }
            middle(
                p,
                b.center() - vec2(28., 0.),
                icon,
                21.,
                if on { LIME } else { c },
                false,
            );
            middle(p, b.center() + vec2(14., 0.), t, 15., c, true);
        }
        let height = r.height();
        let head = y + height * 0.266 + 9.;
        left(p, pos2(x, head), "Pantalla", 20., BRIGHT, true);
        let rows = Rect::from_min_max(pos2(x, head + 29.), pos2(r.right(), r.bottom() - 78.));
        let rh = rows.height() / 4.;
        boxy(p, rows, 15, SURFACE, STROKE);
        let values = [
            (i::MONITOR, "Modo", self.source_label(), Dialog::Source),
            (
                i::FRAME_CORNERS,
                "Resolución",
                DIMS[self.res].1.into(),
                Dialog::Size,
            ),
            (
                i::GAUGE,
                "Frecuencia",
                RATES[self.rate].1.into(),
                Dialog::Rate,
            ),
            (
                i::PALETTE,
                "Calidad",
                QUALITY[self.quality].1.into(),
                Dialog::Quality,
            ),
        ];
        for (idx, (symbol, title, val, d)) in values.into_iter().enumerate() {
            let row = Rect::from_min_size(rows.min + vec2(0., rh * idx as f32), vec2(w, rh));
            if idx != 0 {
                p.hline(
                    row.left() + 17. ..=row.right() - 17.,
                    row.top(),
                    Stroke::new(1_f32, STROKE),
                );
            }
            if !busy {
                let resp = interaction(ui, row.shrink(2.), title);
                if resp.hovered() {
                    p.rect_filled(row.shrink(3.), 11, Color32::from_rgb(35, 36, 42));
                }
                if resp.clicked() {
                    self.dialog = Some(d);
                }
            }
            let cy = row.center().y;
            let compact = w < 357.;
            let fs = if compact { 13. } else { 14.5 };
            middle(p, pos2(x + 25., cy), symbol, 19., MUTED, false);
            left(p, pos2(x + 44., cy), title, fs, MUTED, false);
            let textwidth = w
                - 89.
                - p.layout_no_wrap(title.into(), font(fs, false), MUTED)
                    .size()
                    .x;
            let text = shorten(p, &val, textwidth, fs, true);
            label(
                p,
                pos2(r.right() - 37., cy),
                Align2::RIGHT_CENTER,
                &text,
                fs,
                BRIGHT,
                true,
            );
            if !busy {
                middle(
                    p,
                    pos2(r.right() - 20., cy),
                    i::CARET_DOWN,
                    14.,
                    QUIET,
                    false,
                );
            }
        }
        let btn = Rect::from_min_size(pos2(x, r.bottom() - 54.), vec2(w, 54.));
        let resp = interaction(ui, btn, "conectar");
        let hover = resp.hovered();
        let live = matches!(state, Some(State::Live { .. }));
        let text = if live {
            "Desconectar"
        } else if busy {
            "Cancelar"
        } else if self.needs_niri_login() {
            "Cómo extender"
        } else {
            "Conectar"
        };
        let icon = if busy {
            i::STOP_CIRCLE
        } else if self.needs_niri_login() {
            i::ARROW_RIGHT
        } else if self.wifi {
            i::QR_CODE
        } else {
            i::ARROW_RIGHT
        };
        let bg = match (busy, hover) {
            (true, false) => STROKE,
            (true, true) => Color32::from_gray(68),
            (false, true) => Color32::from_rgb(209, 255, 140),
            _ => LIME,
        };
        p.rect_filled(btn, 14, bg);
        let c = if busy { BRIGHT } else { INK };
        let dx = p.layout_no_wrap(text.into(), font(17., true), c).size().x;
        middle(p, btn.center() - vec2(16., 0.), text, 17., c, true);
        middle(
            p,
            btn.center() + vec2(dx / 2. + 7., 0.),
            icon,
            22.,
            c,
            false,
        );
        if resp.clicked() {
            self.connect(false)
        }
    }
    fn options(&self, d: Dialog) -> Vec<(String, String, bool)> {
        let rows = |choices: &[(u32, &str, &str)], current: usize| {
            choices
                .iter()
                .enumerate()
                .map(|(j, &(_, a, b))| (a.into(), b.into(), j == current))
                .collect::<Vec<_>>()
        };
        match d {
            Dialog::Size => rows(DIMS, self.res),
            Dialog::Rate => rows(RATES, self.rate),
            Dialog::Quality => rows(QUALITY, self.quality),
            Dialog::Source => self
                .sources
                .iter()
                .enumerate()
                .map(|(j, s)| {
                    let desc = match s.id.as_str() {
                        "virtual" if cfg!(target_os = "linux") => {
                            "Usa VKMS para crear una pantalla a la derecha."
                        }
                        NIRI_LOGIN => "Requiere iniciar sesión en Niri + Luma.",
                        NIRI_HEADLESS => {
                            "Añade una pantalla a la derecha en la sesión Niri + Luma."
                        }
                        "virtual" | "extend" => {
                            "Mueve ventanas a una segunda pantalla independiente."
                        }
                        "demo" => "Comprueba el color y el movimiento sin mostrar tus ventanas.",
                        "portal-window" => "Elige una ventana para verla por separado en el iPad.",
                        "portal" => "Selecciona la pantalla en el diálogo del sistema.",
                        _ => "Duplica el contenido de esta pantalla.",
                    };
                    (s.label.clone(), desc.to_string(), j == self.source)
                })
                .collect(),
            Dialog::Device => self
                .devices
                .iter()
                .enumerate()
                .map(|(j, d)| {
                    (
                        d.name.clone(),
                        format!("{} · {}", d.platform, d.hint),
                        j == self.dev,
                    )
                })
                .collect(),
            Dialog::Network => self
                .ips
                .iter()
                .enumerate()
                .map(|(j, ip)| {
                    (
                        ip.to_string(),
                        "La tableta debe poder acceder a esta dirección.".into(),
                        j == self.ip,
                    )
                })
                .collect(),
            _ => vec![],
        }
    }
    fn ipad_setup(&mut self, ctx: &Context) {
        let frame = Frame::new()
            .fill(SURFACE)
            .inner_margin(24)
            .stroke(Stroke::new(1_f32, STROKE))
            .corner_radius(20);
        let mut done = false;
        let selected = self
            .devices
            .get(self.dev)
            .filter(|v| v.platform == "iOS")
            .cloned()
            .or_else(|| self.devices.iter().find(|d| d.platform == "iOS").cloned());
        if let Some(task) = &self.copy_task {
            if let Ok(result) = task.try_recv() {
                self.copy_note = Some(result);
                self.copy_task = None;
            }
        }
        if self
            .download
            .as_ref()
            .is_some_and(|d| Instant::now() >= d.until)
        {
            self.download = None;
            self.copy_note = Some(Err(
                "El enlace caducó. Vuelve a pulsar «Descargar con QR».".into()
            ));
        }
        let modal=Modal::new(Id::new("ipad-setup")).frame(frame).backdrop_color(Color32::from_black_alpha(167)).show(ctx,|ui|{
            ui.set_width(554.);
            let (head,_)=ui.allocate_exact_size(vec2(554.,36.),Sense::hover());
            left(ui.painter(),head.left_center(),"Prepara el iPad sin Mac",22.,BRIGHT,true);
            let close=Rect::from_center_size(head.right_center()-vec2(17.,0.),Vec2::splat(34.));
            let resp=interaction(ui,close,"cerrar-ipad");
            ui.painter().rect_filled(close,10,if resp.hovered(){STROKE}else{BG});
            middle(ui.painter(),close.center(),i::X,18.,MUTED,false);
            done=resp.clicked();
            ui.add_space(12.);
            let (row,_)=ui.allocate_exact_size(vec2(554.,172.),Sense::hover());
            boxy(ui.painter(),row,14,BG,STROKE);
            let (url,title,detail,caption)=match self.download.as_ref(){
                Some(dl)=>(dl.url.as_str(),"Descarga Luma en el iPad","Escanea este código desde la misma red\nprivada. El QR solo descarga el ZIP del visor.\nLa pantalla se enviará por el cable USB-C.","Enlace local · 3 min · HTTP sin cifrado"),
                None if !self.swift=>(crate::ipad::SHELL_STORE,"1. Instala a-Shell mini","Escanea el código con la cámara del iPad.\nAbre la app gratuita y deja el cable USB-C\nconectado para enviar el visor.","App Store  ·  Configuración inicial"),
                None=>(crate::ipad::STORE,"1. Instala Swift Playground","Escanea el código con la cámara del iPad.\nInstala la app gratuita de Apple y ábrela.\nSolo necesitas hacerlo una vez.","App Store  ·  iPadOS 18 o posterior"),
            };
            if self.setup_qr.as_ref().is_none_or(|(old,_)|old!=url){self.setup_qr=Some((url.to_string(),qr(ctx,url)))}
            let code=&self.setup_qr.as_ref().unwrap().1;
            let modules=code.size()[0] as f32;
            let factor=ctx.pixels_per_point();
            let side=(154.*factor/modules).floor()*modules/factor;
            let qr_box=Rect::from_center_size(row.right_center()-vec2(87.,0.),Vec2::splat(side));
            ui.painter().rect_filled(qr_box.expand(3.),9,Color32::WHITE);
            image_at(ui,code,qr_box,0);
            let p=ui.painter();
            left(p,row.min+vec2(18.,28.),title,16.,LIME,true);
            for (j,line) in detail.lines().enumerate(){left(p,row.min+vec2(18.,59.+21.*j as f32),line,14.,BRIGHT,false);}
            left(p,row.min+vec2(18.,140.),caption,13.,QUIET,false);
            ui.add_space(16.);
            ui.label(RichText::new("2. Copia el visor al iPad").font(font(16.,true)).color(BRIGHT));
            ui.add_space(5.);
            let ready=selected.as_ref().is_some_and(|v|!v.id.starts_with("usb:"));
            let status=if self.copy_task.is_some(){"Copiando el visor al iPad por cable…".to_owned()}else if ready{
                format!("{}   ·   USB-C",selected.as_ref().unwrap().name)
            }else{"Conecta el iPad por USB-C. Si aparece «Confiar», acéptalo.".to_owned()};
            ui.label(RichText::new(shorten(ui.painter(),&status,540.,14.,false)).font(font(14.,false)).color(if ready{LIME}else{MUTED}));
            ui.add_space(10.);
            let (area,_)=ui.allocate_exact_size(vec2(554.,43.),Sense::hover());
            let usb_btn=Rect::from_min_size(area.min,vec2(271.,43.));
            let alt_btn=Rect::from_min_size(area.min+vec2(283.,0.),vec2(271.,43.));
            let enabled=ready&&self.copy_task.is_none();
            let copy=enabled.then(||interaction(ui,usb_btn,"copy-usb"));
            let alt=interaction(ui,alt_btn,"download-zip");
            ui.painter().rect_filled(usb_btn,10,if enabled{LIME}else{STROKE});
            middle(ui.painter(),usb_btn.center(),&format!("{}  Copiar por USB",i::USB),15.,if enabled{INK}else{QUIET},true);
            boxy(ui.painter(),alt_btn,10,if alt.hovered(){STROKE}else{BG},STROKE);
            let text=if !self.swift{"Usar Swift Playground"}else if self.download.is_some(){"Cerrar descarga"}else{"Descargar con QR"};
            middle(ui.painter(),alt_btn.center(),&format!("{}  {text}",if self.swift{i::QR_CODE}else{i::DEVICE_TABLET}),15.,BRIGHT,true);
            if copy.is_some_and(|b|b.clicked()) {
                if let Some(dev)=selected{
                    self.download=None;self.copy_note=None;
                    let (tx,rx)=mpsc::channel();
                    self.copy_task=Some(rx);let ctx=ctx.clone();
                    let swift=self.swift; thread::spawn(move||{let _=tx.send(usb::send_ipad_viewer(&dev,swift));ctx.request_repaint();});
                }
            }
            if alt.clicked()&&self.copy_task.is_none(){
               self.copy_note=None;
               if !self.swift{self.swift=true;}else if self.download.is_some(){self.download=None}
               else if let Some(ip)=self.ips.get(self.ip).copied(){
                  match crate::ipad::Download::new(ip){
                     Ok(dl)=>self.download=Some(dl),
                     Err(e)=>self.copy_note=Some(Err(e)),
                  }
               }else{self.copy_note=Some(Err("No se detectó una red privada para la descarga.".into()))}
            }
            ui.add_space(9.);
            let (msg,c)=match &self.copy_note{
                Some(Ok(s))=>(s.as_str(),LIME),
                Some(Err(s))=>(s.as_str(),WARN),
                _ if !self.swift=>("El visor se guarda en la carpeta de a-Shell mini. Solo necesitas copiarlo una vez. Funciona sin Mac y sin Wi-Fi.",MUTED),
                _=>("Por USB se guarda el ZIP en Swift Playground o, si está bloqueado, en Firefox. Tócalo en Archivos para descomprimirlo. El QR requiere una red privada.",MUTED),
            };
            ui.add(Label::new(RichText::new(msg).font(font(13.,false)).color(c)).wrap());
            ui.add_space(13.);
            if !self.swift {
                ui.label(RichText::new("3. Escribe en a-Shell mini y pulsa Intro").font(font(16.,true)).color(BRIGHT));
                ui.add_space(5.);
                ui.label(RichText::new("python3 ~/Documents/luma.py").monospace().size(16.).color(LIME));
                ui.add_space(4.);
                ui.label(RichText::new("Con el visor abierto, cierra esta guía y pulsa Conectar en Luma.").font(font(14.,false)).color(MUTED));
            }else{
            ui.label(RichText::new("3. Abre Luma.swiftpm y pulsa Ejecutar app").font(font(16.,true)).color(BRIGHT));
            ui.add_space(5.);
            ui.add(Label::new(RichText::new("Con el visor abierto en el iPad, cierra esta guía y pulsa Conectar en Luma. Puedes apagar el Wi-Fi durante la transmisión.").font(font(14.,false)).color(MUTED)).wrap());
            if ui.link("Volver a a-Shell mini").clicked() && self.copy_task.is_none(){self.swift=false; self.copy_note=None; self.download=None;}
            }
        });
        if done || modal.should_close() {
            self.dialog = None;
            self.download = None;
            self.setup_qr = None;
        }
    }
    fn modal(&mut self, ctx: &Context, d: Dialog) {
        if d == Dialog::Ipad {
            return self.ipad_setup(ctx);
        }
        let frame = Frame::new()
            .fill(SURFACE)
            .inner_margin(22)
            .stroke(Stroke::new(1_f32, STROKE))
            .corner_radius(20);
        let mut next = Some(d);
        let mut connect = false;
        let modal=Modal::new(Id::new(format!("{d:?}"))).frame(frame).backdrop_color(Color32::from_black_alpha(170)).show(ctx,|ui|{
      ui.set_width(445.);
      let (heading,_)=ui.allocate_exact_size(vec2(445.,44.),Sense::hover());
      let title=match d{
        Dialog::Ipad=>"Preparar iPad",Dialog::Help=>"Guía de conexión",Dialog::Error=>"Revisa la conexión",Dialog::Permission=>"Activar la pantalla virtual",
        Dialog::Source=>"Modo de pantalla",Dialog::Size=>"Resolución máxima",Dialog::Rate=>"Frecuencia máxima",Dialog::Quality=>"Calidad de imagen",
        Dialog::Device=>"Dispositivo USB",Dialog::Network=>"Dirección del ordenador",
        Dialog::NiriLogin=>"Extender escritorio"
      };
      left(ui.painter(),heading.left_center(),title,21.,BRIGHT,true);
      let close=Rect::from_center_size(heading.right_center()-vec2(16.,0.),Vec2::splat(32.));
      let resp=interaction(ui,close,"cerrar");
      ui.painter().rect_filled(close,9,if resp.hovered(){STROKE}else{BG});
      middle(ui.painter(),close.center(),i::X,17.,MUTED,false);
      if resp.clicked(){next=None}
      let copy=|ui:&mut Ui,s:&str|{ui.add(Label::new(RichText::new(s).font(font(14.,false)).color(MUTED)).wrap());ui.add_space(11.);};
      let heading=|ui:&mut Ui,s:&str|{ui.add_space(6.);ui.label(RichText::new(s).font(font(15.,true)).color(BRIGHT));ui.add_space(4.);};
      ui.add_space(10.);
      ScrollArea::vertical().max_height((ctx.screen_rect().height()-160.).min(450.)).show(ui,|ui|{
       ui.set_width(430.);
       match d{
        Dialog::Help=>{
          heading(ui,"Android por USB-C");
          copy(ui,if self.has_adb{"Activa Depuración USB en Opciones de desarrollador. Conecta un cable de datos, desbloquea el equipo y autoriza solo tu ordenador. Al pulsar Conectar se abrirá el navegador."}else{"Instala Android SDK Platform Tools (adb) en el ordenador y activa Depuración USB en Android. Acepta el permiso al conectar un cable de datos."});
          heading(ui,"iPad o iPhone por USB-C");
          copy(ui,"En iPad usa Preparar iPad y ejecuta el visor en a-Shell mini. Si prefieres Swift Playground, puedes elegirlo en esa guía. Para iPhone instala el receptor de iOS con Xcode. Desbloquea el dispositivo. Si aparece «Confiar», acéptalo.");
          heading(ui,"Wi-Fi sin instalar una app");
          copy(ui,"Conecta ambos equipos a la misma red privada. Elige Wi-Fi, pulsa Conectar y escanea el QR con la cámara. La imagen viaja por la red local sin cifrado. Evita las redes públicas.");
          heading(ui,"Segunda pantalla");
          copy(ui,"En Niri + Luma, elige Extender escritorio y arrastra una ventana hacia la derecha. Al desconectar se retira la pantalla temporal. En Niri estándar puedes usar Compartir una ventana. El patrón de prueba permite verificar el cable y el color.");
        }
        Dialog::Error=>copy(ui,&self.message),
        Dialog::NiriLogin=>{
          if virtual_screen::has_niri_launcher() {
            heading(ui,"1. Cambia a Niri + Luma");
            copy(ui,"Guarda tu trabajo y cierra la sesión. Antes de entrar, pulsa «Niri» abajo a la izquierda y elige «Niri + Luma».");
          } else {
            heading(ui,"1. Prepara Niri + Luma");
            copy(ui,"En la carpeta de Luma, ejecuta bash Niri/instalar.sh. Guarda tu trabajo, cierra la sesión y elige «Niri + Luma» en la pantalla de acceso.");
          }
          if self.wifi {
            heading(ui,"2. Conecta por Wi-Fi");
            copy(ui,"Abre Luma y elige Wi-Fi. Tras conectar, escanea el QR desde la tableta en la misma red privada.");
          } else if self.devices.get(self.dev).is_some_and(|d|d.platform=="Android") {
            heading(ui,"2. Conecta el dispositivo por USB-C");
            copy(ui,"Desbloquea el dispositivo y autoriza la depuración USB para este ordenador.");
          } else {
            heading(ui,"2. Conecta el iPad por USB-C");
            copy(ui,"Abre el visor en a-Shell mini con este comando\npython3 ~/Documents/luma.py");
          }
          heading(ui,"3. Extiende el escritorio");
          copy(ui,"En Luma, elige «Extender escritorio» y pulsa «Conectar». Arrastra una ventana a la derecha para verla en la tableta.");
          let (r,resp)=ui.allocate_exact_size(vec2(430.,42.),Sense::click());
          ui.painter().rect_filled(r,12,LIME);
          middle(ui.painter(),r.center(),"Entendido",16.,INK,true);
          if resp.on_hover_cursor(CursorIcon::PointingHand).clicked(){next=None}
        }
        Dialog::Permission=>{
          copy(ui,"Para extender el escritorio en Niri, Linux necesita cargar el módulo VKMS. Al conectarse el visor, el sistema te pedirá autorización para activarlo.");
          copy(ui,"Luma apagará la pantalla virtual al desconectar. El módulo seguirá cargado hasta reiniciar. No se cambia la configuración de arranque.");
          let (r,resp)=ui.allocate_exact_size(vec2(430.,46.),Sense::click());
          ui.painter().rect_filled(r,12,LIME);middle(ui.painter(),r.center(),"Continuar",16.,INK,true);
          if resp.on_hover_cursor(CursorIcon::PointingHand).clicked(){connect=true;next=None}
        }
        _=>{
          if d==Dialog::Size{copy(ui,"Se limita el lado más largo y se conserva la proporción.")}
          if d==Dialog::Rate{copy(ui,"El rendimiento real depende del equipo, el enlace y el visor.")}
          if d==Dialog::Network&&self.ips.is_empty(){copy(ui,"Conéctate a una red IPv4 privada para generar el enlace.")}
          for (j,(title,sub,sel)) in self.options(d).into_iter().enumerate(){
             let (r,resp)=ui.allocate_exact_size(vec2(430.,62.),Sense::click());
             let resp=resp.on_hover_cursor(CursorIcon::PointingHand);
             let p=ui.painter();
             if sel||resp.hovered(){p.rect_filled(r.shrink(1.),11,if sel{Color32::from_rgb(39,47,35)}else{STROKE});}
             left(p,r.min+vec2(13.,19.),&shorten(p,&title,360.,15.,true),15.,if sel{LIME}else{BRIGHT},true);
             left(p,r.min+vec2(13.,41.),&shorten(p,&sub,380.,13.,false),13.,MUTED,false);
             if sel{middle(p,r.right_center()-vec2(22.,0.),i::CHECK,20.,LIME,false);}
             if resp.clicked(){
               match d{Dialog::Size=>self.res=j,Dialog::Quality=>self.quality=j,Dialog::Rate=>self.rate=j,Dialog::Source=>self.source=j,Dialog::Device=>self.dev=j,Dialog::Network=>self.ip=j,_=>{}}
               next=None;
             }
          }
        }
       }
      });
    });
        self.dialog = if modal.should_close() { None } else { next };
        if connect {
            self.connect(true)
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.quit.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(ViewportCommand::Close)
        }
        self.update_devices();
        let mut state = self.session.as_ref().map(Session::state);
        if let Some(State::Finished(result)) = &state {
            if let Err(err) = result {
                self.error(err)
            }
            self.session.take();
            self.qr = None;
            state = None;
        }
        ctx.request_repaint_after(Duration::from_millis(if state.is_some() {
            120
        } else {
            450
        }));
        CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(ctx, |ui| {
                let screen = ui.max_rect();
                let w = screen.width().clamp(740., 1120.);
                let h = screen.height().clamp(545., 745.);
                let outer = Rect::from_center_size(screen.center(), vec2(w, h));
                let margin = if w > 880. { 34. } else { 24. };
                let r = outer.shrink2(vec2(margin, 0.));
                let head = Rect::from_min_size(r.min, vec2(r.width(), h * 0.143));
                self.header(ui, head, &state);
                let main =
                    Rect::from_min_max(head.left_bottom(), r.right_bottom() - vec2(0., h * 0.101));
                let gap = if w >= 855. { 36. } else { 24. };
                let width = (main.width() - gap) * 0.534;
                let left_panel = Rect::from_min_size(main.min, vec2(width, main.height()));
                self.stage(ui, left_panel, &state);
                let right_panel =
                    Rect::from_min_max(pos2(left_panel.right() + gap, main.top()), main.max);
                self.settings(ui, right_panel, &state);
                let p = ui.painter();
                let y = (main.bottom() + r.bottom()) * 0.5;
                let (ico, foot, color) = if self.needs_niri_login() && !self.wifi {
                    (i::INFO, virtual_screen::LOGIN_HINT, CLEAN)
                } else if self.wifi {
                    (
                        i::INFO,
                        "Solo en redes de confianza. Transmisión local sin cifrar.",
                        WARN,
                    )
                } else if matches!(state, Some(State::Live { .. })) {
                    (i::LIGHTNING, "Transmisión por cable", LIME)
                } else if self.devices.is_empty() {
                    (i::SCAN, "Buscando dispositivos USB…", QUIET)
                } else {
                    (i::USB, "Dispositivo USB detectado", MUTED)
                };
                middle(p, pos2(r.left() + 9., y), ico, 17., color, false);
                left(p, pos2(r.left() + 26., y), foot, 13., color, false);
                label(
                    p,
                    pos2(r.right(), y),
                    Align2::RIGHT_CENTER,
                    concat!("Luma   v", env!("CARGO_PKG_VERSION")),
                    12.,
                    QUIET,
                    false,
                );
            });
        if let Some(d) = self.dialog {
            self.modal(ctx, d)
        }
        if let Some(path) = self.preview.clone() {
            if self.start_time.elapsed() > Duration::from_millis(700) {
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
            }
            ctx.request_repaint_after(Duration::from_millis(100));
            for ev in ctx.input(|i| i.events.clone()) {
                if let eg::Event::Screenshot { image, .. } = ev {
                    let raw: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                    image::save_buffer(
                        &path,
                        &raw,
                        image.width() as u32,
                        image.height() as u32,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                    self.preview = None;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Release);
        self.session.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserve_extension_across_discovery_updates() {
        let make = |id: &str| Source {
            id: id.into(),
            label: String::new(),
        };
        let panel = make("monitor:eDP-1");
        let stock = [panel.clone(), make(NIRI_LOGIN), make("portal-window")];
        let live = [make(NIRI_HEADLESS), panel.clone(), make("portal-window")];
        assert_eq!(source_index(&stock, NIRI_HEADLESS), Some(1));
        assert_eq!(source_index(&live, NIRI_LOGIN), Some(0));
        assert_eq!(source_index(&live, "portal-window"), Some(2));
        assert_eq!(source_index(&[panel], NIRI_HEADLESS), None);
    }
}
