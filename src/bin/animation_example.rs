use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    backend::ObjectId,
    delegate_noop,
    protocol::{
        wl_buffer, wl_callback, wl_compositor, wl_registry, wl_shm, wl_shm_pool, wl_surface,
    },
};
use wayland_examples::{BufferInfo, allocator::Allocator};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const SQUARE_SPEED: f64 = 300.0;
const SQUARE_SIZE: usize = 60;

const SQUARE_COLOR: u32 = 0x5560A400;
const BACKGROUND_COLOR: u32 = 0x00000000;

struct SquareState {
    pos_x: f64,
    pos_y: f64,

    speed_x: f64,
    speed_y: f64,
}

impl Default for SquareState {
    fn default() -> Self {
        Self {
            pos_x: 0.0,
            pos_y: 0.0,
            speed_x: SQUARE_SPEED,
            speed_y: SQUARE_SPEED,
        }
    }
}

impl SquareState {
    fn apply_move(&mut self, delta_t: f64, width: usize, height: usize) {
        let max_x = (width - SQUARE_SIZE) as f64;
        let new_x = self.pos_x + (delta_t / 1000.0 * self.speed_x);
        if new_x > max_x {
            self.pos_x = 2.0 * max_x - new_x;
            self.speed_x = -self.speed_x;
        } else if new_x < 0.0 {
            self.pos_x = -new_x;
            self.speed_x = -self.speed_x;
        } else {
            self.pos_x = new_x;
        }

        let max_y = (height - SQUARE_SIZE) as f64;
        let new_y = self.pos_y + (delta_t / 1000.0 * self.speed_y);
        if new_y > max_y {
            self.pos_y = 2.0 * max_y - new_y;
            self.speed_y = -self.speed_y;
        } else if new_y < 0.0 {
            self.pos_y = -new_y;
            self.speed_y = -self.speed_y;
        } else {
            self.pos_y = new_y;
        }
    }

    fn contains(&self, x: usize, y: usize) -> bool {
        let xmin = self.pos_x as usize;
        let xmax = xmin + SQUARE_SIZE;
        let ymin = self.pos_y as usize;
        let ymax = ymin + SQUARE_SIZE;

        xmin <= x && x <= xmax && ymin <= y && y <= ymax
    }
}

struct State {
    running: bool,
    height: usize,
    width: usize,
    last_frame: Option<u32>,
    square: SquareState,
    allocator: Allocator,
    base_surface: wl_surface::WlSurface,
}

struct StateBuilder {
    allocator: Option<Allocator>,
    base_surface: Option<wl_surface::WlSurface>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    state_qh: QueueHandle<State>,
}

impl State {
    fn draw_to_buffer(&mut self, buffer_id: &ObjectId) {
        let pixels = self.allocator.get_buffer_data(buffer_id);

        for y in 0..self.height {
            for x in 0..self.width {
                let buffer_coord = y * self.width + x;
                if self.square.contains(x, y) {
                    pixels[buffer_coord] = SQUARE_COLOR;
                } else {
                    pixels[buffer_coord] = BACKGROUND_COLOR;
                }
            }
        }
    }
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
        toplevel.set_title("Example Window".into());
        base_surface.frame(&self.state_qh, ());
        base_surface.commit();

        State {
            running: true,
            height: 0,
            width: 0,
            last_frame: None,
            square: SquareState::default(),
            allocator: self.allocator.unwrap(),
            base_surface,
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

impl Dispatch<wl_callback::WlCallback, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_callback::WlCallback,
        event: <wl_callback::WlCallback as Proxy>::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { callback_data } = event {
            // request another frame
            state.base_surface.frame(qh, ());

            if let Some(last_frame) = state.last_frame {
                let elapsed = (callback_data - last_frame) as f64;
                state.square.apply_move(elapsed, state.width, state.height);
            }

            let buffer_info = BufferInfo {
                width: state.width,
                height: state.height,
            };
            let buffer = state.allocator.allocate_buffer(buffer_info, qh);
            state.draw_to_buffer(&buffer.id());
            state.base_surface.attach(Some(&buffer), 0, 0);
            state
                .base_surface
                .damage_buffer(0, 0, state.width as i32, state.height as i32);
            state.base_surface.commit();

            state.last_frame = Some(callback_data);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for State {
    fn event(
        state: &mut Self,
        xdg_surface: &xdg_surface::XdgSurface,
        event: <xdg_surface::XdgSurface as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);
            if state.height > 0 && state.width > 0 {
                let buffer_info = BufferInfo {
                    height: state.height,
                    width: state.width,
                };
                let new_buffer = state.allocator.allocate_buffer(buffer_info.clone(), qh);

                state.draw_to_buffer(&new_buffer.id());
                state.base_surface.attach(Some(&new_buffer), 0, 0);
                state.base_surface.commit();
            }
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

                    let surface = compositor.create_surface(&builder.state_qh, ());
                    builder.base_surface = Some(surface);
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
                _ => (),
            }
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
