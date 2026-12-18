//! `list_exports <file> <class> [filter]`: export names of one class in a package.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = std::path::Path::new(&args[1]);
    let bytes = l2_crypto::decrypt_owned(std::fs::read(path).unwrap(), path).unwrap();
    let package = ue2_package::Package::parse(&bytes).unwrap();
    let filter = args.get(3).map(|f| f.to_ascii_lowercase()).unwrap_or_default();
    for export in package.exports() {
        let class = package.object_name(export.class);
        let name = package.name(export.name);
        if class.eq_ignore_ascii_case(&args[2]) && name.to_ascii_lowercase().contains(&filter) {
            println!("{name}");
        }
    }
}
