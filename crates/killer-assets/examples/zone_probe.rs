//! `zone_probe <client>`: the client's zone names (Classic).
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let tables = client.tables().expect("tables");
    println!("{} zonas", tables.zonename.len());
    for z in tables.zonename.iter().take(12) {
        println!("{:?}", z);
    }
}
