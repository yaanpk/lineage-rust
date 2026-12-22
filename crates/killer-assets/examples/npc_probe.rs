//! `npc_probe <client> <id>...`: the client's name, title and title colour of some NPCs.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let tables = client.tables().expect("tables");
    println!("{} npcs", tables.npcname.len());
    for id in &args[2..] {
        let id: u32 = id.parse().unwrap();
        println!("{:?}", tables.npcname.get(&id));
    }
    let titled: Vec<_> = tables.npcname.values().filter(|n| n.title.to_lowercase().contains("raid")).take(5).collect();
    println!("{titled:?}");
}
