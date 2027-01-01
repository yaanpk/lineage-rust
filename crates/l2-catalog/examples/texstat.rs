fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    let raw = std::fs::read(&path).unwrap();
    let data = l2_crypto::decrypt_owned(raw, &path).unwrap();
    let package = ue2_package::Package::parse(&data).unwrap();
    let mut stats = std::collections::BTreeMap::new();
    for export in package.exports() {
        if !package.class_name(export).eq_ignore_ascii_case("Texture") { continue }
        match ue2_assets::read_texture(&package, &data[..], export) {
            Ok(t) => *stats.entry(format!("{:?} {} mips={}", t.format, t.mips[0].width, t.mips.len())).or_insert((0usize, 0usize)) = { let e = stats.get(&format!("{:?} {} mips={}", t.format, t.mips[0].width, t.mips.len())).copied().unwrap_or((0,0)); (e.0 + 1, e.1 + export.serial_size) },
            Err(e) => *stats.entry(format!("erro {e:?}")).or_insert((0, 0)) = (1, 0),
        }
    }
    for (k, v) in stats { println!("{k}: {} texturas, {:.1} MB", v.0, v.1 as f64 / 1e6); }
}
