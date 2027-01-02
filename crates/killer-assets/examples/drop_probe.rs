//! `drop_probe <client> ids...`: an item's ground model as the client loads it.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let drops: Vec<(u32, Option<l2_dat::armorgrp::ItemDrop>)> = args[2..].iter().map(|id| { let id: u32 = id.parse().unwrap(); (id, client.tables().expect("tables").item_icons.get(id).map(|i| i.drop.clone())) }).collect();
    for (id, drop) in drops {
        let Some(drop) = drop else { println!("{id}: sem item"); continue };
        println!("{id}: {drop:?}");
        let asset = killer_assets::pickup::assets::load(&mut client, &drop);
        println!("   peças: {}  faltando: {:?}", asset.pieces.len(), asset.missing);
        for name in drop.meshes.iter().chain(drop.materials.iter()).filter(|n| !n.is_empty()) {
            println!("   {name}: classe {:?}", client.catalog().object_class(name));
            if name == &drop.meshes[0] { println!("   malha: {:?}", client.catalog().try_skeletal_mesh_lod_with_info(name, 0).map(|p| p.0.mesh.sections.len())); }
        }
    }
}
