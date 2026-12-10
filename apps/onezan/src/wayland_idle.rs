//! Keeps a Wayland desktop from going idle, for [`crate::awake`]. onezan's window is an X11
//! one (plugin editors embed only there), and XWayland passes no idle inhibit on to the
//! compositor; desktops without `org.freedesktop.ScreenSaver` on D-Bus (Hyprland with the
//! Omarchy shell, sway with swayidle) heed only Wayland's idle-inhibit protocol, which takes a
//! surface of the client's own.
//!
//! So onezan opens a Wayland connection of its own while it keeps the screen on: a 1×1
//! transparent overlay (a layer-shell surface, taking no input) carrying an idle inhibitor.
//! Compositors without layer shell or idle inhibit (GNOME) answer on D-Bus instead.

use std::fs::OpenOptions;
use std::os::fd::AsFd;

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, delegate_noop};
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1;
use wayland_protocols::wp::idle_inhibit::zv1::client::zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{self, ZwlrLayerShellV1};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{self, ZwlrLayerSurfaceV1};

/// The idle inhibitor, held until dropped.
pub struct Inhibit {
    _conn: Connection,
    queue: EventQueue<State>,
    state: State,
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
    inhibitor: ZwpIdleInhibitorV1,
}

struct State {
    buffer: WlBuffer,
    surface: WlSurface,
    /// The compositor took the surface away (its output went): nothing is inhibited then.
    closed: bool,
}

impl Inhibit {
    /// Takes the inhibitor. An error when there is no Wayland desktop, or it lacks layer shell
    /// or idle inhibit.
    pub fn hold() -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("no Wayland desktop: {e}"))?;
        let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        let missing =
            |what: &'static str| move |e: wayland_client::globals::BindError| format!("the desktop has no {what}: {e}");
        let compositor: WlCompositor = globals.bind(&qh, 4..=6, ()).map_err(missing("wl_compositor"))?;
        let shm: WlShm = globals.bind(&qh, 1..=1, ()).map_err(missing("wl_shm"))?;
        let layers: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ()).map_err(missing("layer shell"))?;
        let inhibits: ZwpIdleInhibitManagerV1 = globals.bind(&qh, 1..=1, ()).map_err(missing("idle inhibit"))?;

        let buffer = transparent_pixel(&shm, &qh)?;
        let surface = compositor.create_surface(&qh, ());
        // No input: clicks and the pointer go through to what is below.
        let region = compositor.create_region(&qh, ());
        surface.set_input_region(Some(&region));
        region.destroy();
        let layer = layers.get_layer_surface(
            &surface,
            None,
            zwlr_layer_shell_v1::Layer::Overlay,
            "onezan-awake".into(),
            &qh,
            (),
        );
        layer.set_size(1, 1);
        layer.set_anchor(zwlr_layer_surface_v1::Anchor::Top | zwlr_layer_surface_v1::Anchor::Left);
        layer.set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
        layer.set_exclusive_zone(-1);
        surface.commit();
        let mut state = State {
            buffer,
            surface: surface.clone(),
            closed: false,
        };
        // The configure comes back: the pixel is shown (see `Dispatch<ZwlrLayerSurfaceV1>`).
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        if state.closed {
            return Err("the desktop closed the inhibiting surface".into());
        }
        // Only once the surface is shown: Hyprland looks at an inhibitor's surface when the
        // inhibitor comes, and one on a surface not yet mapped inhibits nothing.
        let inhibitor = inhibits.create_inhibitor(&surface, &qh, ());
        queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
        Ok(Self {
            _conn: conn,
            queue,
            state,
            surface,
            layer,
            inhibitor,
        })
    }

    /// Answers what the compositor sent meanwhile (a new configure), without waiting.
    pub fn keep_up(&mut self) {
        if let Some(guard) = self.queue.prepare_read() {
            let _ = guard.read();
        }
        let _ = self.queue.dispatch_pending(&mut self.state);
        let _ = self.queue.flush();
    }
}

impl Drop for Inhibit {
    fn drop(&mut self) {
        self.inhibitor.destroy();
        self.layer.destroy();
        self.surface.destroy();
        self.state.buffer.destroy();
        let _ = self.queue.flush();
    }
}

/// A 1×1 buffer of one transparent pixel, in a file in shared memory.
fn transparent_pixel(shm: &WlShm, qh: &QueueHandle<State>) -> Result<WlBuffer, String> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, Into::into);
    let path = dir.join(format!("onezan-awake-{}", std::process::id()));
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    // Only the open file is needed: the name goes at once.
    let _ = std::fs::remove_file(&path);
    file.set_len(4).map_err(|e| e.to_string())?;
    let pool = shm.create_pool(file.as_fd(), 4, qh, ());
    let buffer = pool.create_buffer(0, 1, 1, 4, wl_shm::Format::Argb8888, qh, ());
    pool.destroy();
    Ok(buffer)
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                layer.ack_configure(serial);
                state.surface.attach(Some(&state.buffer), 0, 0);
                state.surface.damage_buffer(0, 0, 1, 1);
                state.surface.commit();
            }
            zwlr_layer_surface_v1::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: WlCompositor);
delegate_noop!(State: ignore WlShm);
delegate_noop!(State: WlShmPool);
delegate_noop!(State: ignore WlBuffer);
delegate_noop!(State: ignore WlSurface);
delegate_noop!(State: WlRegion);
delegate_noop!(State: ZwlrLayerShellV1);
delegate_noop!(State: ZwpIdleInhibitManagerV1);
delegate_noop!(State: ZwpIdleInhibitorV1);
