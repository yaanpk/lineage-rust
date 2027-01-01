fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let loaded = client.load_level(&args[2]).expect("mapa");
    for actor in &loaded.level.actors {
        println!("{} {} {:?} {:?}", actor.class, actor.name, actor.placement.location, actor.placement.rotation);
    }
}
