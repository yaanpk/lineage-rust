//! `list_classes <file>`: how many exports of each class a package has, with a few names.
fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    let bytes = l2_crypto::decrypt_owned(std::fs::read(&path).unwrap(), &path).unwrap();
    let package = ue2_package::Package::parse(&bytes).unwrap();
    let mut by_class: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for export in package.exports() {
        by_class.entry(package.class_name(export).to_string()).or_default().push(package.name(export.name).to_string());
    }
    for (class, names) in by_class {
        println!("{class}: {} {:?}", names.len(), names.iter().take(6).collect::<Vec<_>>());
    }
}
