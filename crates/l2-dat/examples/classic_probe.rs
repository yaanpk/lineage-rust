//! `classic_probe <decrypted L2GameDataName> <decrypted Chargrp_Classic>`
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let names = l2_dat::classic::read_game_data_names(&std::fs::read(&a[1]).unwrap()).unwrap();
    println!("{} nomes", names.len());
    let rows = l2_dat::classic::read_chargrp(&std::fs::read(&a[2]).unwrap(), &names).unwrap();
    for row in &rows {
        println!("{} raça {} classe {} sexo {} corpo {:?} rosto {:?}", row.name, row.race, row.class_id, row.sex, row.body_parts[1].meshes, row.face_meshes.first());
    }
}
