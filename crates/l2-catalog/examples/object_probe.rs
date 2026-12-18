//! `object_probe <client root> <Package.Object>...`: whether each object resolves, plain and with the Classic maps preferred.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    for classic in [false, true] {
        let mut catalog = l2_catalog::Catalog::open(std::path::Path::new(&args[1]));
        if classic {
            catalog.prefer_classic_maps();
        }
        for path in &args[2..] {
            let found = catalog.inspect_object(path, "", |package, _, export| Some(package.object_path(export.class))).is_some();
            println!("classic={classic} {path}: {}", if found { "encontrado" } else { "AUSENTE" });
        }
    }
}
