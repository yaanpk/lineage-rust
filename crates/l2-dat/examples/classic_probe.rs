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
    if let Some(item_path) = a.get(4) {
        let items = l2_dat::classic::read_itemname(&std::fs::read(item_path).unwrap(), &names).unwrap();
        println!("{} itens", items.len());
        for item in items.iter().filter(|i| [57, 1060, 2497, 6656].contains(&i.id)) {
            println!("{:?}", (item.id, &item.name, &item.add_name, item.description.chars().take(40).collect::<String>()));
        }
    }
    if let Some(dir) = a.get(5) {
        let dir = std::path::Path::new(dir);
        let (weapons, wi) = l2_dat::classic::read_weapongrp(&std::fs::read(dir.join("Weapongrp_Classic.bin")).unwrap(), &names).unwrap();
        println!("{} armas, {} ícones; {:?}", weapons.len(), wi.len(), weapons.iter().find(|w| w.id == 2).map(|w| (&w.meshes, &w.textures, w.body_part)));
        let (armors, ai) = l2_dat::classic::read_armorgrp(&std::fs::read(dir.join("Armorgrp_Classic.bin")).unwrap(), &names).unwrap();
        println!("{} armaduras, {} ícones; {:?}", armors.len(), ai.len(), armors.iter().find(|a| a.id == 1146).map(|a| (a.body_part, &a.rows[4].meshes, &a.rows[4].textures)));
        let (etc, ei) = l2_dat::classic::read_etcitemgrp(&std::fs::read(dir.join("EtcItemgrp_Classic.bin")).unwrap(), &names).unwrap();
        println!("{} etc, {} ícones; adena {:?}", etc.len(), ei.len(), ei.iter().find(|i| i.id == 57).map(|i| &i.icons[0]));
    }
    if let Some(grp) = a.get(7) {
        let icons = l2_dat::classic::read_skillgrp_icons(&std::fs::read(grp).unwrap(), &names).unwrap();
        println!("{} ícones de skill; 3/1 = {:?}, 1177/1 = {:?}", icons.len(), icons.get(&(3, 1)), icons.get(&(1177, 1)));
    }
    if let Some(skill_path) = a.get(6) {
        let skills = l2_dat::classic::read_skillname(&std::fs::read(skill_path).unwrap()).unwrap();
        println!("{} skills; {:?}", skills.len(), skills.iter().filter(|s| [3, 1177, 1011].contains(&s.id)).take(4).map(|s| (s.id, s.level, &s.name)).collect::<Vec<_>>());
    }
    for row in &rows {
        println!("{} raça {} classe {} sexo {} corpo {:?} rosto {:?}", row.name, row.race, row.class_id, row.sex, row.body_parts[1].meshes, row.face_meshes.first());
    }
}
