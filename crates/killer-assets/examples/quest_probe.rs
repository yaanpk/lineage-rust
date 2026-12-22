//! `quest_probe <client>`: how many quest steps the client knows and a few with their target.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let tables = client.tables().expect("tables");
    println!("{} passos", tables.questname.len());
    for q in tables.questname.values().filter(|q| q.target_loc != [0.0; 3]).take(5) {
        println!("{} {} {:?} {:?} {}", q.id, q.state, q.title, q.target_loc, q.target_name);
    }
    println!("{} raids: {:?}", tables.raids.len(), tables.raids.iter().take(3).collect::<Vec<_>>());
}
