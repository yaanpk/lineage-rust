//! Tries to read skeletal meshes from a client folder: `mesh_probe <client root> <Package.Mesh>...`.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut catalog = l2_catalog::Catalog::open(std::path::Path::new(&args[1]));
    for path in &args[2..] {
        let package = path.split('.').next().unwrap_or_default();
        println!("{path}: pacote {:?}", catalog.package_status(package));
        match catalog.try_skeletal_mesh(path) {
            Ok(mesh) => {
                println!("  ok: {} materiais, slots {:?}, tex idx {:?}, {} textures, hair_kind {}, seções {}", mesh.mesh.materials.len(), mesh.mesh.section_material_slots, mesh.mesh.material_texture_indices, mesh.mesh.textures.len(), mesh.mesh.hair_kind, mesh.mesh.sections.len());
                if let Some(anim) = mesh.animation.as_deref() {
                    match catalog.mesh_animation(anim) {
                        Some(a) => println!("  animação ok: {} sequências: {:?}", a.sequences.len(), a.sequences.iter().map(|s| s.name.as_str()).take(60).collect::<Vec<_>>()),
                        None => println!("  animação NÃO lida"),
                    }
                }
            }
            Err(error) => println!("  erro: {error:?}"),
        }
    }
}
