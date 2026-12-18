//! `actor_props <client root> <package> <class>...`: Tag, Location and Rotation of a level's actors of these classes.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = std::path::PathBuf::from(format!("{}/Maps/{}.unr", args[1], args[2]));
    let bytes = l2_crypto::decrypt_owned(std::fs::read(&path).unwrap(), &path).unwrap();
    let package = ue2_package::Package::parse(&bytes).unwrap();
    for export in package.exports() {
        let class = package.class_name(export);
        if !args[3..].iter().any(|c| c.eq_ignore_ascii_case(class)) {
            continue;
        }
        let name = package.name(export.name);
        let Ok(props) = ue2_assets::object_properties(&package, &bytes, export) else { println!("{class} {name}: sem propriedades"); continue };
        let tag = ue2_assets::find(&props, "Tag").and_then(|p| p.name_value(&package));
        let loc = ue2_assets::find(&props, "Location").and_then(|p| p.vector());
        let rot = ue2_assets::find(&props, "Rotation").and_then(|p| p.rotator());
        let names: Vec<_> = props.iter().map(|p| p.name.to_string()).collect();
        println!("{class} {name}: tag {tag:?} loc {loc:?} rot {rot:?} props {names:?}");
    }
}
