//! Game icons (`icon.skill0003`, `icon.etc_adena_i00`...) as egui textures for the phone HUD,
//! decoded from the client's packages on a worker thread so the screen never waits for them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

type Decoded = (String, Option<(u32, u32, Vec<u8>)>);

pub struct HudIcons {
    requests: Sender<String>,
    decoded: Receiver<Decoded>,
    asked: HashSet<String>,
    textures: HashMap<String, egui::TextureHandle>,
}

impl std::fmt::Debug for HudIcons {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HudIcons({} carregados)", self.textures.len())
    }
}

impl HudIcons {
    pub fn new(root: PathBuf) -> Self {
        let (requests, wanted) = channel::<String>();
        let (done, decoded) = channel::<Decoded>();
        std::thread::Builder::new()
            .name("hud-icons".into())
            .spawn(move || {
                let Ok(mut client) = killer_assets::client::Client::open(&root) else { return };
                while let Ok(name) = wanted.recv() {
                    let image = client.catalog().try_texture_raw(&name).ok().and_then(|raw| {
                        let mip = raw.mips.first()?;
                        let rgba = ue2_assets::decode_rgba(raw.format, &ue2_assets::Mip { width: mip.width, height: mip.height, data: &mip.data }, raw.palette.as_deref()).ok()?;
                        Some((mip.width, mip.height, rgba))
                    });
                    if image.is_none() {
                        log::warn!("ícone {name} não carregou");
                    }
                    if done.send((name, image)).is_err() {
                        return;
                    }
                }
            })
            .ok();
        Self { requests, decoded, asked: HashSet::new(), textures: HashMap::new() }
    }

    /// Registers what the worker finished. Call once a frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((name, image)) = self.decoded.try_recv() {
            if let Some((width, height, rgba)) = image
                && rgba.len() == width as usize * height as usize * 4
            {
                let image = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
                let handle = ctx.load_texture(format!("icon:{name}"), image, egui::TextureOptions::LINEAR);
                self.textures.insert(name.to_ascii_lowercase(), handle);
            }
        }
    }

    /// The texture of `name`, asking for it the first time; `None` until it is ready.
    pub fn get(&mut self, name: &str) -> Option<egui::TextureId> {
        let key = name.to_ascii_lowercase();
        if let Some(handle) = self.textures.get(&key) {
            return Some(handle.id());
        }
        if !name.is_empty() && self.asked.insert(key) {
            let _ = self.requests.send(name.to_string());
        }
        None
    }
}
