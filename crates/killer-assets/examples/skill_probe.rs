//! `skill_probe <client> <id>...`: Classic skillgrp rows of some skills.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let tables = client.tables().expect("tables");
    println!("{} linhas", tables.skillgrp.icons().count());
    for id in &args[2..] {
        let id: u32 = id.parse().unwrap();
        println!("{:?}", tables.skillgrp.lookup(id, 1));
    }
}
