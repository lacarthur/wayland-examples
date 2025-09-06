use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop,
    protocol::{
        wl_buffer, wl_callback, wl_compositor,
        wl_pointer::{self, ButtonState},
        wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
    },
};
use wayland_examples::{BufferInfo, allocator::Allocator};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const SQUARE_SIZE: usize = 40;

const SQUARE_COLOR: u32 = 0xFFFFFFFF;
const BACKGROUND_COLOR: u32 = 0x00000000;

const BTN_LEFT: u32 = 0x110;

#[derive(Copy, Clone)]
struct SurfacePosition {
    x: f64,
    y: f64,
}

struct State {
    running: bool,
    height: usize,
    width: usize,
    square_top_left: SurfacePosition,
    cursor: Option<SurfacePosition>,
    // if the user is currently dragging the square, this is `Some(offset)` where `offset` is the
    // difference between the top left corner of the square the cursor's position on the square. If the user
    // is not dragging the square, this is `None`.
    is_dragging: Option<SurfacePosition>,
    allocator: Allocator,
    base_surface: wl_surface::WlSurface,
}

impl State {
    fn draw_to_buffer(&mut self, buffer: &wl_buffer::WlBuffer) {
        let pixels = self.allocator.get_buffer_data(&buffer.id());

        let xmin = self.square_top_left.x as usize;
        let ymin = self.square_top_left.y as usize;
        let xmax = xmin + SQUARE_SIZE;
        let ymax = ymin + SQUARE_SIZE;

        for y in 0..self.height {
            for x in 0..self.width {
                let buffer_coord = y * self.width + x;
                if xmin <= x && x <= xmax && ymin <= y && y <= ymax {
                    pixels[buffer_coord] = SQUARE_COLOR;
                } else {
                    pixels[buffer_coord] = BACKGROUND_COLOR;
                }
            }
        }
    }

    fn square_contains(&self, position: SurfacePosition) -> bool {
        let xmin = self.square_top_left.x;
        let xmax = xmin + SQUARE_SIZE as f64;
        let ymin = self.square_top_left.y;
        let ymax = ymin + SQUARE_SIZE as f64;

        xmin <= position.x && position.x <= xmax && ymin <= position.y && position.y <= ymax
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for State {
    fn event(
        _: &mut Self,
        proxy: &xdg_wm_base::XdgWmBase,
        event: <xdg_wm_base::XdgWmBase as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            proxy.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &xdg_surface::XdgSurface,
        event: <xdg_surface::XdgSurface as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        qhandle: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            proxy.ack_configure(serial);

            if state.width > 0 && state.height > 0 {
                let buffer_info = BufferInfo {
                    width: state.width,
                    height: state.height,
                };
                let buffer = state.allocator.allocate_buffer(buffer_info, qhandle);

                state.draw_to_buffer(&buffer);

                state.base_surface.attach(Some(&buffer), 0, 0);
                state
                    .base_surface
                    .damage_buffer(0, 0, state.width as i32, state.height as i32);
                state.base_surface.commit();
            }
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

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for State {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: <xdg_toplevel::XdgToplevel as wayland_client::Proxy>::Event,
        _: &(),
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
                state.width = width as usize;
                state.height = height as usize;
            }
            _ => (),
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
        qhandle: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial: _,
                surface: _,
                surface_x,
                surface_y,
            } => {
                state.cursor = Some(SurfacePosition {
                    x: surface_x,
                    y: surface_y,
                });
            }
            wl_pointer::Event::Leave {
                serial: _,
                surface: _,
            } => {
                state.is_dragging = None;
                state.cursor = None;
            }
            wl_pointer::Event::Button {
                serial: _,
                time: _,
                button,
                state: WEnum::Value(button_state),
            } if button == BTN_LEFT => match button_state {
                ButtonState::Pressed => {
                    let cursor_pos = state.cursor.unwrap();
                    if state.square_contains(cursor_pos) {
                        state.is_dragging = Some(SurfacePosition {
                            x: state.square_top_left.x - cursor_pos.x,
                            y: state.square_top_left.y - cursor_pos.y,
                        });
                    }
                    state.base_surface.frame(qhandle, ());
                }
                ButtonState::Released => {
                    state.is_dragging = None;
                }
                _ => (),
            },
            wl_pointer::Event::Motion {
                time: _,
                surface_x,
                surface_y,
            } => {
                state.cursor = Some(SurfacePosition {
                    x: surface_x,
                    y: surface_y,
                });
            }
            wl_pointer::Event::Frame => {
                if let Some(offset) = state.is_dragging {
                    state.square_top_left = SurfacePosition {
                        x: (offset.x + state.cursor.unwrap().x)
                            .clamp(0.0, (state.width - SQUARE_SIZE) as f64),
                        y: (offset.y + state.cursor.unwrap().y)
                            .clamp(0.0, (state.height - SQUARE_SIZE) as f64),
                    };
                }
            }
            _ => (),
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: <wl_callback::WlCallback as Proxy>::Event,
        _: &(),
        _: &Connection,
        qhandle: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { callback_data: _ } = event {
            if state.is_dragging.is_some() {
                state.base_surface.frame(qhandle, ());
            }
            let buffer = state.allocator.allocate_buffer(
                BufferInfo {
                    height: state.height,
                    width: state.width,
                },
                qhandle,
            );
            state.draw_to_buffer(&buffer);
            state.base_surface.attach(Some(&buffer), 0, 0);
            state
                .base_surface
                .damage(0, 0, state.width as i32, state.height as i32);
            state.base_surface.commit();
        }
    }
}

struct StateBuilder {
    allocator: Option<Allocator>,
    base_surface: Option<wl_surface::WlSurface>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    state_qh: QueueHandle<State>,
}

impl StateBuilder {
    fn done(&self) -> bool {
        self.allocator.is_some() && self.base_surface.is_some() && self.wm_base.is_some()
    }

    fn build(self) -> State {
        let wm_base = self.wm_base.unwrap();
        let base_surface = self.base_surface.unwrap();

        let xdg_surface = wm_base.get_xdg_surface(&base_surface, &self.state_qh, ());
        let toplevel = xdg_surface.get_toplevel(&self.state_qh, ());

        toplevel.set_title("Dragging the Cube Example".into());
        base_surface.commit();

        State {
            running: true,
            height: 0,
            width: 0,
            square_top_left: SurfacePosition { x: 0.0, y: 0.0 },
            is_dragging: None,
            cursor: None,
            allocator: self.allocator.unwrap(),
            base_surface,
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for StateBuilder {
    fn event(
        builder: &mut Self,
        proxy: &wl_registry::WlRegistry,
        event: <wl_registry::WlRegistry as Proxy>::Event,
        _: &(),
        _: &Connection,
        qhandle: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            version,
            interface,
        } = event
        {
            match &interface[..] {
                "wl_compositor" => {
                    let compositor =
                        proxy.bind::<wl_compositor::WlCompositor, _, _>(name, version, qhandle, ());

                    let surface = compositor.create_surface(&builder.state_qh, ());
                    builder.base_surface = Some(surface);
                }
                "wl_shm" => {
                    let shm = proxy.bind(name, version, qhandle, ());

                    let allocator = Allocator::new(0, shm, &builder.state_qh);
                    builder.allocator = Some(allocator);
                }
                "xdg_wm_base" => {
                    let wm_base = proxy.bind::<xdg_wm_base::XdgWmBase, _, _>(
                        name,
                        version,
                        &builder.state_qh,
                        (),
                    );
                    builder.wm_base = Some(wm_base);
                }
                "wl_seat" => {
                    proxy.bind::<wl_seat::WlSeat, _, _>(name, version, &builder.state_qh, ());
                }
                _ => (),
            }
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
        base_surface: None,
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

delegate_noop!(StateBuilder: ignore wl_compositor::WlCompositor);
delegate_noop!(StateBuilder: ignore wl_shm::WlShm);

delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_surface::WlSurface);
