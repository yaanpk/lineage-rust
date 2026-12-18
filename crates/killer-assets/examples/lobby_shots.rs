//! `lobby_shots <client> <map>`: the camera shots of each scene tag in a map.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let loaded = client.load_level(&args[2]).expect("mapa");
    for (tag, shots) in &loaded.level.shots {
        println!("{tag}: {:?}", shots.iter().map(|s| format!("{:?}", s.placement)).collect::<Vec<_>>());
    }
}
