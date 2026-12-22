//! `npc_probe <client> <id>...`: an NPC's client name, title and the skills its npcgrp lists.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let tables = client.tables().expect("tables");
    for id in &args[2..] {
        let id: u32 = id.parse().unwrap();
        println!("{:?}", tables.npcname.get(&id).map(|n| (&n.name, &n.title)));
        if let Some(npc) = tables.npcgrp.get(id) {
            for skill in &npc.skills {
                let name = (1..20).find_map(|level| tables.skillname.get(&(*skill, level))).map(|s| (s.level, s.name.clone(), s.description.clone()));
                println!("  {skill}: {name:?}");
            }
        }
    }
}
