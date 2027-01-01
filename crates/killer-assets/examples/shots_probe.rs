fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    for map in &args[2..] {
        let loaded = client.load_level(map).expect("mapa");
        println!("== {map}: {} shots", loaded.level.shots.len());
        for (tag, shots) in &loaded.level.shots {
            println!("  {tag}: {:?}", shots.iter().map(|s| s.placement.location).collect::<Vec<_>>());
        }
    }
}
