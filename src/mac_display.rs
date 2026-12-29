//! Extension on a local Mac. The private API boundary is confined to
//! mac_display.m and the handle is owned by precisely one session.
use std::{ffi::c_void, ptr::NonNull, thread, time::Duration};

unsafe extern "C" {
    fn luma_mac_available() -> i32;
    fn luma_mac_create(width: u32, height: u32, fps: u32, id: *mut u32) -> *mut c_void;
    fn luma_mac_ready(id: u32, width: u32, height: u32) -> i32;
    fn luma_mac_release(handle: *mut c_void);
}

pub struct Display {
    handle: NonNull<c_void>,
    pub source: String,
}

impl Drop for Display {
    fn drop(&mut self) {
        // SAFETY: the handle is an ARC-retained value returned by
        // luma_mac_create, never exposed, cloned, or freed elsewhere.
        unsafe { luma_mac_release(self.handle.as_ptr()) };
    }
}

pub fn available() -> bool {
    // SAFETY: only looks up runtime capabilities and the current display.
    unsafe { luma_mac_available() != 0 }
}

pub fn create(width: u32, height: u32, fps: u32) -> Result<Display, String> {
    if !(64..=8192).contains(&width) || !(64..=8192).contains(&height) || !(1..=120).contains(&fps)
    {
        return Err("El modo de pantalla de macOS no es válido.".into());
    }
    if !available() {
        return Err("Este Mac no ofrece la interfaz de pantalla virtual de Luma.".into());
    }
    let mut id = 0;
    // SAFETY: the bridge only writes one CGDirectDisplayID to this local
    // pointer during the call. A null result carries no ownership.
    let raw = unsafe { luma_mac_create(width, height, fps, &mut id) };
    let handle = NonNull::new(raw)
        .ok_or("macOS no pudo crear la pantalla. Prueba con una resolución menor y 60 Hz.")?;
    let display = Display {
        handle,
        source: format!("monitor:{id}"),
    };
    // WindowServer publishes a new display asynchronously. Fail closed if
    // the system mirrors it, gives it a different mode or makes it primary.
    for _ in 0..50 {
        // SAFETY: only scalar values are passed. The ARC handle is live.
        if unsafe { luma_mac_ready(id, width, height) != 0 } {
            return Ok(display);
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err("macOS no activó una pantalla extendida independiente. Revisa Pantallas en Ajustes del Sistema.".into())
}
