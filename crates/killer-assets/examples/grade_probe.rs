fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let tables = client.tables().expect("tables");
    for id in &args[2..] {
        let id: u32 = id.parse().unwrap();
        println!("{id} {:?} grade={:?}", tables.itemname.get(&id).map(|n| &n.name), tables.item_grade(id));
    }
}
