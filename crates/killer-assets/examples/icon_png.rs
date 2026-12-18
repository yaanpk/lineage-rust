//! `icon_png <client> <out dir> <texture>...`: decodes textures to PNG.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    for name in &args[3..] {
        match client.catalog().try_texture_raw(name) {
            Ok(raw) => {
                let mip = raw.mips.first().unwrap();
                let rgba = ue2_assets::decode_rgba(raw.format, &ue2_assets::Mip { width: mip.width, height: mip.height, data: &mip.data }, raw.palette.as_deref()).unwrap();
                killer_assets::textures::write_png(std::path::Path::new(&format!("{}/{name}.png", args[2])), mip.width, mip.height, &rgba).unwrap();
                println!("{name}: {}x{} {:?}", mip.width, mip.height, raw.format);
            }
            Err(e) => println!("{name}: erro {e:?}"),
        }
    }
}
