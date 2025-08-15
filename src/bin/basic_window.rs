use wayland_client::{
    delegate_noop, protocol::{
        wl_buffer, wl_compositor, wl_registry,
        wl_shm,
        wl_shm_pool, wl_surface,
    }, Connection, Dispatch, Proxy, QueueHandle
};

use wayland_exo::{allocator::Allocator, BufferInfo};

use log::debug;

use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const INIT_WIDTH: usize = 300;
const INIT_HEIGHT: usize = 200;

struct State {
    running: bool,
    width: usize,
    height: usize,
    allocator: Option<Allocator>,
    base_surface: Option<wl_surface::WlSurface>,
    buffer: Option<wl_buffer::WlBuffer>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    xdg_surface: Option<(xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel)>,
}

fn main() {
    env_logger::init();
    let conn = Connection::connect_to_env().unwrap();
    let display = conn.display();
    let mut event_queue = conn.new_event_queue();
    let qh = event_queue.handle();

    let _registry = display.get_registry(&qh, ());

    let mut state = State {
        running: true,
        width: INIT_WIDTH,
        height: INIT_HEIGHT,
        allocator: None, 
        base_surface: None,
        buffer: None,
        wm_base: None,
        xdg_surface: None,
    };

    while state.running {
        event_queue.blocking_dispatch(&mut state).unwrap();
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

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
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
                    debug!("Initialiazing compositor...");
                    let compositor =
                        registry.bind::<wl_compositor::WlCompositor, _, _>(name, version, qh, ());

                    debug!("Initializing suface...");
                    let surface = compositor.create_surface(qh, ());
                    state.base_surface = Some(surface);

                    if state.wm_base.is_some() && state.xdg_surface.is_none() {
                        state.init_xdg_surface(qh);
                    }
                }
                "wl_shm" => {
                    let shm = registry.bind::<wl_shm::WlShm, _, _>(name, version, qh, ());
                    let init_size = state.width * state.height * 4;

                    debug!("Initializing allocator");
                    let mut allocator = Allocator::new(init_size, shm, qh);

                    let buffer = allocator.allocate_buffer(wayland_exo::BufferInfo { height: state.height, width: state.width }, qh);
                    state.buffer = Some(buffer);
                    state.allocator = Some(allocator);
                    state.draw_to_buffer();
                }
                "xdg_wm_base" => {
                    let wm_base = registry.bind(name, version, qh, ());
                    state.wm_base = Some(wm_base);

                    if state.base_surface.is_some() && state.xdg_surface.is_none() {
                        state.init_xdg_surface(qh);
                    }
                }
                _ => (),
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
            state.allocator.as_mut().unwrap().buffer_released(proxy.clone());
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
            let new_buffer = state.allocator.as_mut().unwrap().allocate_buffer(BufferInfo { height: state.height, width: state.width }, qh);

            state.buffer = Some(new_buffer.clone());
            state.draw_to_buffer();

            let surface = state.base_surface.as_ref().unwrap();
            surface.attach(Some(&new_buffer), 0, 0);
            surface.commit();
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
            xdg_toplevel::Event::Configure { width, height, states: _ } => {
                debug!("Resizing window : {width}x{height}.");
                state.width = if width == 0 { INIT_WIDTH } else { width as usize };
                state.height = if height == 0 { INIT_HEIGHT } else { height as usize};
            },
            _ => (),
        }
    }
}

impl State {
    fn init_xdg_surface(&mut self, qh: &QueueHandle<State>) {
        let wm_base = self.wm_base.as_ref().unwrap();
        let base_surface = self.base_surface.as_ref().unwrap();

        let xdg_surface = wm_base.get_xdg_surface(base_surface, qh, ());
        let toplevel = xdg_surface.get_toplevel(qh, ());

        toplevel.set_title("A fantastic window!".into());

        base_surface.commit();

        self.xdg_surface = Some((xdg_surface, toplevel));
    }

    fn draw_to_buffer(&mut self) {
        let buf_id = self.buffer.as_ref().unwrap().id();
        let pixels = self.allocator.as_mut().unwrap().get_buffer_data(&buf_id);

        for y in 0..self.height {
            for x in 0..self.width {
                if (x + y / 8 * 8)%16 < 8{
                    pixels[y * self.width + x] = 0xff666666;
                }
                else {
                    pixels[y * self.width + x] = 0xffeeeeee;
                }
            }
        }
    }
}

delegate_noop!(State: ignore wl_compositor::WlCompositor);
delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_surface::WlSurface);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
