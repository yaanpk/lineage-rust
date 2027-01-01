//! Builds the phone's copy of a Classic client: only the files the app reads.
//!
//! Roots: the Classic world's map tiles, every asset the client's tables name (NPCs, armour,
//! weapons, items, skill icons, sounds…), the interface packages the phone HUD draws with, and the
//! text files of `system`. From there every package's import table is followed, so a mesh that
//! takes its material from another package brings that package too.
//!
//! Usage: `l2pack <cliente completo> <pasta de saída>`; writes the files plus `manifest.json`
//! (the app's download format) and `l2pack.txt` (what went in and why, with sizes).

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Folders that hold packages, with their extension.
const PACKAGE_FOLDERS: [(&str, &str); 8] = [
    ("SysTextures", "utx"),
    ("Textures", "utx"),
    ("StaticMeshes", "usx"),
    ("Animations", "ukx"),
    ("Maps", "unr"),
    ("Sounds", "uax"),
    ("system", "u"),
    ("Voice", "uax"),
];

/// Classic world tiles (the world map's extent: regions 15..27 × 10..26).
const TILES_X: std::ops::RangeInclusive<i32> = 15..=27;
const TILES_Y: std::ops::RangeInclusive<i32> = 10..=26;

/// Interface packages the phone HUD draws with, beyond what the tables name.
const UI_PACKAGES: [&str; 3] = ["L2UI_CT1", "L2WorldMap", "l2zonename_Classic"];

/// Lobby maps (character select).
const EXTRA_MAPS: [&str; 3] = ["Entry", "Lobby01", "Lobby02"];

include!(concat!(env!("OUT_DIR"), "/code_packages.rs"));

/// Text and data files of `system` the app may read; binaries (dll, exe, cef) stay out.
const SYSTEM_EXTENSIONS: [&str; 7] = ["dat", "int", "ini", "xdat", "gly", "htm", "txt"];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("uso: l2pack <pasta do cliente completo> <pasta de saída>");
        std::process::exit(2);
    }
    if let Err(error) = run(Path::new(&args[1]), Path::new(&args[2])) {
        eprintln!("erro: {error}");
        std::process::exit(1);
    }
}

fn child(root: &Path, name: &str) -> Option<PathBuf> {
    fs::read_dir(root).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name)))
}

fn system_dir(root: &Path) -> Option<PathBuf> {
    child(root, "system_en").or_else(|| child(root, "system"))
}

/// Every package of the client: lower-case name to file.
fn index_packages(root: &Path) -> HashMap<String, PathBuf> {
    let mut files = HashMap::new();
    for (folder, extension) in PACKAGE_FOLDERS {
        let dir = if folder == "system" { system_dir(root) } else { child(root, folder) };
        let Some(dir) = dir else { continue };
        for path in fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension))
                && let Some(stem) = path.file_stem()
            {
                files.entry(stem.to_string_lossy().to_lowercase()).or_insert(path);
            }
        }
    }
    files
}

/// `Package.Object` tokens in a text: the part before the first dot of each.
fn package_tokens(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    let mut i = 0;
    while i < bytes.len() {
        if word(bytes[i]) && (i == 0 || !word(bytes[i - 1])) {
            let start = i;
            while i < bytes.len() && word(bytes[i]) {
                i += 1;
            }
            if i + 1 < bytes.len() && bytes[i] == b'.' && word(bytes[i + 1]) && !bytes[start..i].iter().all(|b| b.is_ascii_digit() || *b == b'-') {
                out.insert(text[start..i].to_lowercase());
            }
        } else {
            i += 1;
        }
    }
    out
}

struct Pack {
    root: PathBuf,
    packages: HashMap<String, PathBuf>,
    /// Relative path to (file, why).
    files: BTreeMap<PathBuf, (PathBuf, String)>,
}

impl Pack {
    fn add(&mut self, path: &Path, why: &str) -> bool {
        let Ok(relative) = path.strip_prefix(&self.root) else { return false };
        if self.files.contains_key(relative) {
            return false;
        }
        self.files.insert(relative.to_path_buf(), (path.to_path_buf(), why.to_string()));
        true
    }
}

fn run(root: &Path, out: &Path) -> Result<(), String> {
    l2_dat::set_classic_protocol(286);
    let packages = index_packages(root);
    println!("{} pacotes no cliente", packages.len());
    let mut pack = Pack { root: root.to_path_buf(), packages, files: BTreeMap::new() };
    let mut queue: VecDeque<(String, String)> = VecDeque::new();

    // system: the data and text files.
    let system = system_dir(root).ok_or("pasta system_en/system não encontrada")?;
    for path in fs::read_dir(&system).map_err(|e| e.to_string())?.flatten().map(|e| e.path()) {
        let wanted = path.is_file() && path.extension().is_some_and(|e| SYSTEM_EXTENSIONS.iter().any(|w| e.eq_ignore_ascii_case(w)));
        if wanted {
            pack.add(&path, "system");
        }
    }
    for folder in ["L2text_classic", "L2text"] {
        if let Some(dir) = child(root, folder) {
            for path in fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()) {
                pack.add(&path, folder);
            }
        }
    }

    // The tables as the app reads them: every asset name they hold.
    let mut client = killer_assets::client::Client::open(root).map_err(|e| e.to_string())?;
    let tables = client.tables().map_err(|e| e.to_string())?;
    let text = format!("{tables:?}");
    let named = package_tokens(&text);
    println!("tabelas: {} nomes de pacote", named.len());
    if named.len() < 50 {
        return Err(format!("as tabelas do cliente não carregaram (só {} nomes); confira se a pasta tem system_en ou system com os .dat do Classic", named.len()));
    }
    for name in named {
        queue.push_back((name, "tabelas".into()));
    }
    // Sky, weather and time-of-day settings name packages too.
    for path in pack.files.values().map(|(p, _)| p.clone()).collect::<Vec<_>>() {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("int") || e.eq_ignore_ascii_case("ini")) {
            let raw = fs::read(&path).unwrap_or_default();
            let text = if raw.starts_with(&[0xff, 0xfe]) {
                String::from_utf16_lossy(&raw[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
            } else {
                String::from_utf8_lossy(&raw).into_owned()
            };
            for name in package_tokens(&text) {
                queue.push_back((name, format!("{}", path.file_name().unwrap_or_default().to_string_lossy())));
            }
        }
    }
    for name in UI_PACKAGES {
        queue.push_back((name.to_lowercase(), "interface".into()));
    }
    for name in CODE_PACKAGES {
        queue.push_back((name.to_string(), "citado no código".into()));
    }
    // Music named by the tables (ogg files, not packages).
    if let Some(music) = child(root, "music") {
        let mut names: BTreeSet<String> = BTreeSet::new();
        for list in tables.musicinfo.values() {
            names.extend(list.iter().map(|n| n.to_lowercase()));
        }
        for path in fs::read_dir(&music).into_iter().flatten().flatten().map(|e| e.path()) {
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            if names.contains(&stem) || text.contains(&format!("\"{}\"", path.file_stem().unwrap_or_default().to_string_lossy())) {
                pack.add(&path, "música");
            }
        }
    }
    // The world.
    let mut tiles = 0;
    for x in TILES_X {
        for y in TILES_Y {
            let tile = format!("{x}_{y}");
            if let Ok(path) = client.level_path(&tile) {
                tiles += 1;
                queue.push_back((path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase(), format!("mapa {tile}")));
            }
        }
    }
    for map in EXTRA_MAPS {
        queue.push_back((map.to_lowercase(), "lobby".into()));
    }
    println!("{tiles} blocos do mundo");

    // Follow imports.
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut missing: BTreeSet<String> = BTreeSet::new();
    while let Some((name, why)) = queue.pop_front() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let Some(path) = pack.packages.get(&name).cloned() else {
            missing.insert(name);
            continue;
        };
        pack.add(&path, &why);
        if let Some(imports) = l2_catalog::package_imports(&path) {
            for import in imports {
                let import = import.to_lowercase();
                if !seen.contains(&import) {
                    queue.push_back((import, format!("importado por {name}")));
                }
            }
        }
    }

    // Copy, hash, report.
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut manifest = Vec::new();
    let mut report = String::new();
    let mut total = 0u64;
    let mut by_folder: BTreeMap<String, u64> = BTreeMap::new();
    for (relative, (source, why)) in &pack.files {
        let target = out.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let size = copy_hashed(source, &target)?;
        let sha = size.1;
        let size = size.0;
        total += size;
        let folder = relative.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
        *by_folder.entry(folder).or_default() += size;
        let path = relative.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
        report.push_str(&format!("{:>12}  {path}  ({why})\n", size));
        manifest.push(serde_json::json!({ "path": path, "size": size, "sha256": sha }));
    }
    fs::write(out.join("manifest.json"), serde_json::to_vec(&serde_json::json!({ "files": manifest })).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut head = format!("total: {} arquivos, {:.1} MB\n", pack.files.len(), total as f64 / 1e6);
    for (folder, size) in &by_folder {
        head.push_str(&format!("  {folder}: {:.1} MB\n", *size as f64 / 1e6));
    }
    head.push_str(&format!("nomes sem pacote no cliente: {}\n\n", missing.len()));
    fs::write(out.join("l2pack.txt"), head.clone() + &report).map_err(|e| e.to_string())?;
    print!("{head}");
    Ok(())
}

/// Copies `from` to `to` and returns (size, sha256 hex). Skips the copy when `to` already has
/// the same size and modification is newer (a second run only hashes).
fn copy_hashed(from: &Path, to: &Path) -> Result<(u64, String), String> {
    let mut input = fs::File::open(from).map_err(|e| format!("{}: {e}", from.display()))?;
    let mut output = fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = input.read(&mut buffer).map_err(|e| format!("{}: {e}", from.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        output.write_all(&buffer[..n]).map_err(|e| format!("{}: {e}", to.display()))?;
        size += n as u64;
    }
    Ok((size, hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_tokens_take_the_part_before_the_first_dot() {
        let found = package_tokens("mesh: \"LineageMonsters.gremlin_m00\", tex: [\"LineageMonstersTex.gremlin_t00\"], x: 1.5, Icon.etc_i");
        assert_eq!(found.into_iter().collect::<Vec<_>>(), vec!["icon", "lineagemonsters", "lineagemonsterstex"]);
    }
}
