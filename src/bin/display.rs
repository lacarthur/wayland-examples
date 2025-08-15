use wayland_client::Connection;

fn main() {
    let conn = Connection::connect_to_env().unwrap();

    let _display = conn.display();

    println!("Connection established!");
}
