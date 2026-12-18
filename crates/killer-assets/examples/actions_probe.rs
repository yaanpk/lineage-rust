//! `actions_probe <client>`: action ids, icons and names.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let tables = client.tables().expect("tables");
    for a in tables.actions.iter().take(40) {
        println!("{} {} {:?} {:?}", a.id, a.category, a.icon, a.name);
    }
}
