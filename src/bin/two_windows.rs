use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum,
    backend::ObjectId,
    delegate_noop,
    protocol::{
        wl_buffer, wl_compositor,
        wl_pointer::{self, ButtonState},
        wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
    },
};
use wayland_examples::{BufferInfo, allocator::Allocator};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const BTN_LEFT: u32 = 0x110;

#[derive(Clone)]
struct SurfaceState {
    surface: wl_surface::WlSurface,
    height: usize,
    width: usize,
}

impl SurfaceState {
    fn new(
        surface: wl_surface::WlSurface,
        wm_base: &xdg_wm_base::XdgWmBase,
        qh: &QueueHandle<State>,
        marker: SurfaceMarker,
    ) -> Self {
        let title = match marker {
            SurfaceMarker::Surface1 => "Window 1",
            SurfaceMarker::Surface2 => "Window 2",
        }
        .into();

        let state = Self {
            surface,
            height: 0,
            width: 0,
        };
        let xdg_surface = wm_base.get_xdg_surface(&state.surface, qh, marker);
        let toplevel = xdg_surface.get_toplevel(qh, marker);

        toplevel.set_title(title);
        state.surface.commit();

        state
    }
}

struct State {
    running: bool,
    allocator: Allocator,
    surface1: SurfaceState,
    surface2: SurfaceState,
    is_surface1_white: bool,
    cursor_surface: Option<wl_surface::WlSurface>,
}

struct StateBuilder {
    allocator: Option<Allocator>,
    surface1: Option<wl_surface::WlSurface>,
    surface2: Option<wl_surface::WlSurface>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    state_qh: QueueHandle<State>,
}

#[derive(Copy, Clone)]
enum SurfaceMarker {
    Surface1,
    Surface2,
}

impl State {
    fn draw_to_buffer(&mut self, buffer_id: &ObjectId, surface: SurfaceMarker) {
        let (surface_state, color) = match (surface, self.is_surface1_white) {
            (SurfaceMarker::Surface1, true) => (&self.surface1, 0xFFFFFFFF),
            (SurfaceMarker::Surface2, true) => (&self.surface2, 0x00000000),
            (SurfaceMarker::Surface1, false) => (&self.surface1, 0x00000000),
            (SurfaceMarker::Surface2, false) => (&self.surface2, 0xFFFFFFFF),
        };
        let pixels = self.allocator.get_buffer_data(buffer_id);

        for y in 0..surface_state.height {
            for x in 0..surface_state.width {
                pixels[y * surface_state.width + x] = color;
            }
        }
    }

    fn switch(&mut self) {
        self.is_surface1_white = !self.is_surface1_white;
    }

    fn redraw(&mut self, marker: &SurfaceMarker, qh: &QueueHandle<Self>) {
        let surface_state = match marker {
            SurfaceMarker::Surface1 => &self.surface1,
            SurfaceMarker::Surface2 => &self.surface2,
        };

        if surface_state.height > 0 && surface_state.width > 0 {
            let buffer_info = BufferInfo {
                height: surface_state.height,
                width: surface_state.width,
            };
            let new_buffer = self.allocator.allocate_buffer(buffer_info, qh);

            // cloning this because draw to buffer borrows mutably
            let surface = surface_state.surface.clone();

            self.draw_to_buffer(&new_buffer.id(), *marker);
            surface.attach(Some(&new_buffer), 0, 0);
            surface.commit();
        }
    }
}

impl StateBuilder {
    fn done(&self) -> bool {
        self.allocator.is_some()
            && self.surface1.is_some()
            && self.surface2.is_some()
            && self.wm_base.is_some()
    }

    fn build(self) -> State {
        let wm_base = self.wm_base.unwrap();
        let surface1 = self.surface1.unwrap();
        let surface2 = self.surface2.unwrap();

        State {
            running: true,
            allocator: self.allocator.unwrap(),
            surface1: SurfaceState::new(
                surface1,
                &wm_base,
                &self.state_qh,
                SurfaceMarker::Surface1,
            ),
            surface2: SurfaceState::new(
                surface2,
                &wm_base,
                &self.state_qh,
                SurfaceMarker::Surface2,
            ),
            is_surface1_white: true,
            cursor_surface: None,
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &wl_buffer::WlBuffer,
        event: <wl_buffer::WlBuffer as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            state.allocator.buffer_released(proxy.clone());
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, SurfaceMarker> for State {
    fn event(
        state: &mut Self,
        xdg_surface: &xdg_surface::XdgSurface,
        event: <xdg_surface::XdgSurface as wayland_client::Proxy>::Event,
        marker: &SurfaceMarker,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);

            state.redraw(marker, qh);
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, SurfaceMarker> for State {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: <xdg_toplevel::XdgToplevel as wayland_client::Proxy>::Event,
        marker: &SurfaceMarker,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Close => state.running = false,
            xdg_toplevel::Event::Configure {
                width,
                height,
                states: _,
            } => {
                let surface_state = match marker {
                    SurfaceMarker::Surface1 => &mut state.surface1,
                    SurfaceMarker::Surface2 => &mut state.surface2,
                };
                surface_state.width = width as usize;
                surface_state.height = height as usize;
            }
            _ => (),
        }
    }
}

fn main() {
    let conn = Connection::connect_to_env().unwrap();
    let display = conn.display();
    let mut builder_event_queue = conn.new_event_queue();

    let _registry = display.get_registry(&builder_event_queue.handle(), ());

    let mut event_queue = conn.new_event_queue();
    let mut state_builder = StateBuilder {
        state_qh: event_queue.handle(),
        allocator: None,
        surface1: None,
        surface2: None,
        wm_base: None,
    };

    while !state_builder.done() {
        builder_event_queue
            .blocking_dispatch(&mut state_builder)
            .unwrap();
    }

    let mut state = state_builder.build();
    while state.running {
        event_queue.blocking_dispatch(&mut state).unwrap();
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for StateBuilder {
    fn event(
        builder: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: <wl_registry::WlRegistry as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        qh: &wayland_client::QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        {
            match &interface[..] {
                "wl_compositor" => {
                    let compositor =
                        registry.bind::<wl_compositor::WlCompositor, _, _>(name, version, qh, ());

                    let surface1 = compositor.create_surface(&builder.state_qh, ());
                    let surface2 = compositor.create_surface(&builder.state_qh, ());
                    builder.surface1 = Some(surface1);
                    builder.surface2 = Some(surface2);
                }
                "wl_shm" => {
                    let shm = registry.bind(name, version, qh, ());
                    let allocator = Allocator::new(0, shm, &builder.state_qh);
                    builder.allocator = Some(allocator);
                }
                "xdg_wm_base" => {
                    let wm_base = registry.bind::<xdg_wm_base::XdgWmBase, _, _>(
                        name,
                        version,
                        &builder.state_qh,
                        (),
                    );
                    builder.wm_base = Some(wm_base);
                }
                "wl_seat" => {
                    registry.bind::<wl_seat::WlSeat, _, _>(name, version, &builder.state_qh, ());
                }
                _ => (),
            }
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        proxy: &wl_seat::WlSeat,
        event: <wl_seat::WlSeat as Proxy>::Event,
        _: &(),
        _: &Connection,
        qhandle: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        {
            if capabilities.contains(wl_seat::Capability::Pointer) {
                proxy.get_pointer(qhandle, ());
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: <wl_pointer::WlPointer as Proxy>::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial: _,
                surface,
                surface_x: _,
                surface_y: _,
            } => {
                state.cursor_surface = Some(surface);
            }
            wl_pointer::Event::Leave {
                serial: _,
                surface: _,
            } => {
                state.cursor_surface = None;
            }
            wl_pointer::Event::Button {
                serial: _,
                time: _,
                button,
                state: WEnum::Value(ButtonState::Released),
            } if button == BTN_LEFT => {
                if let Some(surface) = &state.cursor_surface {
                    if *surface == state.surface1.surface && state.is_surface1_white
                        || (*surface == state.surface2.surface && !state.is_surface1_white)
                    {
                        state.switch();
                        state.redraw(&SurfaceMarker::Surface1, qh);
                        state.redraw(&SurfaceMarker::Surface2, qh);
                    }
                }
            }
            _ => (),
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        proxy: &xdg_wm_base::XdgWmBase,
        event: <xdg_wm_base::XdgWmBase as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            proxy.pong(serial);
        }
    }
}

delegate_noop!(StateBuilder: ignore wl_compositor::WlCompositor);
delegate_noop!(StateBuilder: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_surface::WlSurface);
