//! `list_group <file> <group>`: texture names inside one group of a package.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = std::path::Path::new(&args[1]);
    let bytes = l2_crypto::decrypt_owned(std::fs::read(path).unwrap(), path).unwrap();
    let package = ue2_package::Package::parse(&bytes).unwrap();
    for export in package.exports() {
        if package.object_name(export.outer).eq_ignore_ascii_case(&args[2]) {
            println!("{} {}", package.object_name(export.class), package.name(export.name));
        }
    }
}
