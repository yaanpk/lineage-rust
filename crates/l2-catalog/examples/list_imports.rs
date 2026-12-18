//! `list_imports <file>`: the packages a package imports from.
fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    let bytes = l2_crypto::decrypt_owned(std::fs::read(&path).unwrap(), &path).unwrap();
    let package = ue2_package::Package::parse(&bytes).unwrap();
    for import in package.imports() {
        if package.name(import.class_name).eq_ignore_ascii_case("Package") && matches!(import.outer, ue2_package::ObjectRef::Null) {
            println!("{}", package.name(import.name));
        }
    }
}
