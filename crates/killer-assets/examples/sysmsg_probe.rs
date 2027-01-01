//! `sysmsg_probe <client> ids...`: system messages and dyes as the client tables load them.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let tables = client.tables().expect("tables");
    println!("systemmsg {} henna {}", tables.systemmsg.len(), tables.hennagrp.len());
    for id in &args[2..] {
        let id: u32 = id.parse().unwrap();
        println!("{id} {:?}", tables.systemmsg.get(&id).map(|m| (&m.text, m.color, m.group)));
    }
}
