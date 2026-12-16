//! `classic_probe <decrypted L2GameDataName> <decrypted Chargrp_Classic>`
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let names = l2_dat::classic::read_game_data_names(&std::fs::read(&a[1]).unwrap()).unwrap();
    println!("{} nomes", names.len());
    let rows = l2_dat::classic::read_chargrp(&std::fs::read(&a[2]).unwrap(), &names).unwrap();
    if let Some(npc_path) = a.get(3) {
        let npcs = l2_dat::classic::read_npcgrp(&std::fs::read(npc_path).unwrap(), &names).unwrap();
        println!("{} npcs", npcs.len());
        for npc in npcs.iter().filter(|n| [30001, 20001, 22001, 30080].contains(&n.id)) {
            println!("{:?}", (npc.id, &npc.class, &npc.mesh, &npc.textures, npc.speed, npc.shows_bars));
        }
    }
    for row in &rows {
        println!("{} raça {} classe {} sexo {} corpo {:?} rosto {:?}", row.name, row.race, row.class_id, row.sex, row.body_parts[1].meshes, row.face_meshes.first());
    }
}
