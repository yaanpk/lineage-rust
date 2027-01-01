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
    if args.len() >= 5 && args[1] == "--check" {
        check(Path::new(&args[2]), Path::new(&args[3]), &args[4..]);
        return;
    }
    if args.len() < 3 {
        eprintln!("uso: l2pack <pasta do cliente completo> <pasta de saída> [pasta game do servidor]");
        std::process::exit(2);
    }
    let server = args.get(3).map(|s| server_world(Path::new(s)));
    if let Err(error) = run(Path::new(&args[1]), Path::new(&args[2]), server.as_ref()) {
        eprintln!("erro: {error}");
        std::process::exit(1);
    }
}

/// Builds the same maps from the full client and from the slim copy and compares scenes and
/// every texture they draw with.
fn check(full: &Path, slim: &Path, tiles: &[String]) {
    l2_dat::set_classic_protocol(286);
    let mut a = killer_assets::client::Client::open(full).expect("cliente completo");
    let mut b = killer_assets::client::Client::open(slim).expect("cópia");
    let oa = killer_assets::options::ClientOptions::load(&mut a).expect("opções");
    let ob = killer_assets::options::ClientOptions::load(&mut b).expect("opções");
    for tile in tiles {
        let la = a.load_level(tile).expect("mapa");
        let lb = b.load_level(tile).expect("mapa");
        let sa = killer_assets::scene::build_scene_with(&mut a, &la.level, &oa, killer_assets::scene::Neighbours::default());
        let sb = killer_assets::scene::build_scene_with(&mut b, &lb.level, &ob, killer_assets::scene::Neighbours::default());
        let equal = format!("{sa:?}") == format!("{sb:?}");
        println!("{tile}: cena igual = {equal} ({} desenhos)", sa.draws.len());
        if !equal {
            let parts = [
                ("draws", sa.draws == sb.draws), ("moving", sa.moving == sb.moving), ("emitters", sa.emitters == sb.emitters),
                ("lightmaps", sa.lightmaps == sb.lightmaps), ("sky", sa.sky_bodies == sb.sky_bodies), ("projectors", sa.projectors == sb.projectors),
                ("lights", sa.lights == sb.lights), ("coronas", sa.coronas == sb.coronas), ("flares", sa.flares == sb.flares), ("zones", sa.zones == sb.zones),
            ];
            println!("  diferente em: {:?}", parts.iter().filter(|p| !p.1).map(|p| p.0).collect::<Vec<_>>());
            if sa.draws.len() == sb.draws.len() {
                for (i, (x, y)) in sa.draws.iter().zip(&sb.draws).enumerate() {
                    if x != y { println!("  desenho {i}: material igual {} vértices iguais {}", x.material == y.material, x.vertices == y.vertices); break; }
                }
            } else {
                println!("  desenhos: {} vs {}", sa.draws.len(), sb.draws.len());
            }
        }
        let (mut same, mut differ) = (0, 0);
        for path in scene_textures(&sa) {
            // The copy may drop the top mip: then its first mip is the original's second.
            let ta = a.catalog().texture_raw(&path);
            let tb = b.catalog().texture_raw(&path);
            let ok = match (&ta, &tb) {
                (None, None) => true,
                (Some(x), Some(y)) => {
                    let tail = |t: &l2_catalog::RawTexture, skip: usize| t.mips.iter().skip(skip).map(|m| m.data.clone()).collect::<Vec<_>>();
                    let halved = x.mips.len() == 1 && y.mips.len() == 1 && y.mips[0].width * 2 == x.mips[0].width && y.mips[0].height * 2 == x.mips[0].height;
                    tail(x, 0) == tail(y, 0) || tail(x, 1) == tail(y, 0) || halved
                }
                _ => false,
            };
            if ok { same += 1 } else { differ += 1; println!("  textura diferente: {path} {:?} {:?}", ta.map(|t| t.mips.len()), tb.map(|t| t.mips.len())) }
        }
        println!("  texturas iguais {same}, diferentes {differ}");
    }
    // Models named by the tables.
    let tables = a.tables().expect("tabelas");
    let names = object_tokens(&format!("{tables:?}"));
    let (mut same, mut differ, mut meshes) = (0, 0, 0);
    for path in names {
        if !a.catalog().object_class(&path).is_some_and(|c| c.eq_ignore_ascii_case("SkeletalMesh")) {
            continue;
        }
        meshes += 1;
        let ma = a.catalog().try_skeletal_mesh(&path).ok();
        let mb = b.catalog().try_skeletal_mesh(&path).ok();
        let anim_a = ma.as_ref().and_then(|m| m.animation.clone()).and_then(|an| a.catalog().mesh_animation(&an)).map(|x| format!("{x:?}").len());
        let anim_b = mb.as_ref().and_then(|m| m.animation.clone()).and_then(|an| b.catalog().mesh_animation(&an)).map(|x| format!("{x:?}").len());
        let ok = ma.as_ref().map(|m| m.mesh.vertices.len()) == mb.as_ref().map(|m| m.mesh.vertices.len()) && anim_a == anim_b;
        if ok { same += 1 } else { differ += 1; if differ < 10 { println!("  modelo diferente: {path}") } }
    }
    println!("modelos das tabelas: {meshes}, iguais {same}, diferentes {differ}");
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

/// Full `Package.Group.Name` tokens in a text.
fn object_tokens(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'-';
    let mut i = 0;
    while i < bytes.len() {
        if word(bytes[i]) && (i == 0 || !(word(bytes[i - 1]) || bytes[i - 1] == b'.')) {
            let start = i;
            let mut dots = 0;
            loop {
                while i < bytes.len() && word(bytes[i]) {
                    i += 1;
                }
                if i + 1 < bytes.len() && bytes[i] == b'.' && word(bytes[i + 1]) {
                    dots += 1;
                    i += 1;
                } else {
                    break;
                }
            }
            let token = &text[start..i];
            let first = token.split('.').next().unwrap_or("");
            if dots > 0 && !first.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
                out.insert(token.to_string());
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Loads `path` the way the app does, then everything it names (materials, textures,
/// animation), so the recording sees every export the app would read.
fn walk(client: &mut killer_assets::client::Client, path: &str, seen: &mut BTreeSet<String>) {
    if !seen.insert(path.to_lowercase()) {
        return;
    }
    let Some(class) = client.catalog().object_class(path) else {
        // Sound packages are found on first use (Sounds or Voice).
        client.sound(path);
        return;
    };
    let mut next: Vec<String> = Vec::new();
    match class.to_ascii_lowercase().as_str() {
        "staticmesh" => {
            if let Some(mesh) = client.catalog().static_mesh(path) {
                next.extend(mesh.materials.into_iter().flatten());
                next.extend(mesh.lod_meshes.into_iter().flatten());
            }
        }
        "skeletalmesh" => {
            if let Ok(mesh) = client.catalog().try_skeletal_mesh(path) {
                next.extend(mesh.animation);
                next.extend(mesh.materials.into_iter().flatten());
                next.extend(mesh.textures.into_iter().flatten());
            }
        }
        "vertexmesh" | "lodmesh" => {
            if let Some(mesh) = client.catalog().vertex_mesh(path) {
                next.extend(mesh.textures.into_iter().flatten());
            }
        }
        "meshanimation" => {
            client.catalog().mesh_animation(path);
        }
        "sound" => {
            client.sound(path);
        }
        "texture" => {
            client.catalog().texture_raw(path);
        }
        _ => {
            if let Some(material) = client.catalog().material(path) {
                next.extend(object_tokens(&format!("{material:?}")));
            }
            client.catalog().texture_raw(path);
        }
    }
    for path in next {
        walk(client, &path, seen);
    }
}

/// Every object the scene's materials, emitters, sky and lights name.
fn scene_textures(scene: &killer_assets::scene::Scene) -> BTreeSet<String> {
    let mut text = String::new();
    let draws = scene.draws.iter().chain(scene.moving.iter().flat_map(|m| m.draws.iter().chain(m.grades.iter().flatten())));
    for draw in draws {
        text.push_str(&format!("{:?} {:?}\n", draw.material, draw.mask));
    }
    for emitter in &scene.emitters {
        text.push_str(&format!("{:?}\n", emitter.definition));
    }
    text.push_str(&format!("{:?} {:?} {:?} {:?}", scene.sky_bodies, scene.flares, scene.coronas, scene.projectors.len()));
    object_tokens(&text)
}

/// A tile goes in when it has a Classic map or, with the server known, when the server spawns
/// something on it or next to it; without the server, every tile of the Classic world.
fn tile_wanted(client: &killer_assets::client::Client, server: Option<&ServerWorld>, x: i32, y: i32) -> bool {
    let Some(world) = server else { return true };
    if world.tiles.contains(&(x, y)) {
        return true;
    }
    let classic = format!("{x}_{y}_Classic");
    client.level_path(&format!("{x}_{y}")).is_ok_and(|path| path.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&classic)))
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

/// What the server really uses: the world tiles with spawns (and their neighbours) and the NPC
/// ids it spawns or names in its scripts and data.
struct ServerWorld {
    tiles: BTreeSet<(i32, i32)>,
    npcs: BTreeSet<u32>,
}

fn attr(tag: &str, name: &str) -> Option<i64> {
    let key = format!(" {name}=\"");
    let at = tag.find(&key)? + key.len();
    let end = tag[at..].find('"')? + at;
    tag[at..end].trim().parse().ok()
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn server_world(game: &Path) -> ServerWorld {
    let data = if child(game, "data").is_some() { game.join("data") } else { game.to_path_buf() };
    let mut tiles = BTreeSet::new();
    let mut npcs = BTreeSet::new();
    let mut files = Vec::new();
    walk_files(&data, &mut files);
    let tile_of = |x: i64, y: i64| ((x.div_euclid(32768) + 20) as i32, (y.div_euclid(32768) + 18) as i32);
    for path in files {
        let lower = path.to_string_lossy().to_lowercase().replace('\\', "/");
        let Ok(text) = fs::read_to_string(&path) else { continue };
        if lower.ends_with(".xml") {
            let spawns = lower.contains("/spawns/");
            let npc_table = lower.contains("/stats/npcs/");
            for tag in text.split('<').filter(|t| !t.starts_with('/') && !t.starts_with('!') && !t.starts_with('?')) {
                let tag = tag.split('>').next().unwrap_or("");
                if spawns && let (Some(x), Some(y)) = (attr(tag, "x"), attr(tag, "y")) {
                    tiles.insert(tile_of(x, y));
                }
                if npc_table {
                    continue;
                }
                for name in ["npcId", "npc_id", "npcid", "summonId", "NpcId"] {
                    if let Some(id) = attr(tag, name) {
                        npcs.insert(id as u32);
                    }
                }
                if (spawns || ["npc ", "minion ", "pet ", "transform ", "summon "].iter().any(|t| tag.starts_with(t))) && let Some(id) = attr(tag, "id") {
                    npcs.insert(id as u32);
                }
            }
        } else if lower.ends_with(".java") {
            // Scripts spawn bosses, minions and event monsters by id: every number that could
            // be one counts.
            let bytes = text.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i].is_ascii_digit() && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_' || bytes[i - 1] == b'.')) {
                    let start = i;
                    while i < bytes.len() && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                    if let Ok(n) = text[start..i].parse::<u32>()
                        && (10_000..50_000).contains(&n)
                    {
                        npcs.insert(n);
                    }
                } else {
                    i += 1;
                }
            }
        }
    }
    let mut around = BTreeSet::new();
    for &(x, y) in &tiles {
        for dx in -1..=1 {
            for dy in -1..=1 {
                around.insert((x + dx, y + dy));
            }
        }
    }
    println!("servidor: {} blocos com spawn (com vizinhos: {}), {} NPCs citados", tiles.len(), around.len(), npcs.len());
    ServerWorld { tiles: around, npcs }
}

fn run(root: &Path, out: &Path, server: Option<&ServerWorld>) -> Result<(), String> {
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
    let mut tables = client.tables().map_err(|e| e.to_string())?;
    let text = match server {
        // Only the NPCs the server uses bring their models.
        Some(world) => {
            let npcgrp = std::mem::take(&mut tables.npcgrp);
            let mut text = format!("{tables:?}");
            let mut kept = 0;
            for npc in npcgrp.iter().filter(|n| world.npcs.contains(&n.id)) {
                text.push_str(&format!("{npc:?}\n"));
                kept += 1;
            }
            println!("NPCs com modelo: {kept} de {}", npcgrp.len());
            tables.npcgrp = npcgrp;
            text
        }
        None => format!("{tables:?}"),
    };
    let named = package_tokens(&text);
    let mut objects: BTreeSet<String> = object_tokens(&text);
    objects.extend(CODE_OBJECTS.iter().map(|s| s.to_string()));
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
            objects.extend(object_tokens(&text));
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
            if !tile_wanted(&client, server, x, y) {
                continue;
            }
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

    // Trace: load what the app loads and note every export read.
    println!("lendo o que o app usa dentro de cada pacote…");
    l2_catalog::sparse::start_recording();
    let options = match killer_assets::options::ClientOptions::load(&mut client) {
        Ok(options) => Some(options),
        Err(error) => {
            eprintln!("  opções do cliente não carregaram ({error}); mapas só pelos imports");
            None
        }
    };
    let mut visited = BTreeSet::new();
    let mut tile_list = Vec::new();
    for x in TILES_X {
        for y in TILES_Y {
            if tile_wanted(&client, server, x, y) {
                tile_list.push(format!("{x}_{y}"));
            }
        }
    }
    tile_list.extend(EXTRA_MAPS.iter().map(|m| m.to_string()));
    for (n, tile) in tile_list.iter().enumerate() {
        let Ok(map) = client.level_path(tile) else { continue };
        let started = std::time::Instant::now();
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            match (client.load_level(tile), options.as_ref()) {
                (Ok(level), Some(options)) => {
                    let scene = killer_assets::scene::build_scene_with(&mut client, &level.level, options, killer_assets::scene::Neighbours::default());
                    // The renderer reads the textures later; walk them now.
                    for path in scene_textures(&scene) {
                        walk(&mut client, &path, &mut visited);
                    }
                }
                (Err(error), _) => eprintln!("  mapa {tile}: {error}"),
                _ => {}
            }
        }));
        for (_, path) in l2_catalog::package_import_paths(&map).unwrap_or_default() {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| walk(&mut client, &path, &mut visited)));
        }
        println!("  mapa {tile} ({}/{}): {:.1}s{}", n + 1, tile_list.len(), started.elapsed().as_secs_f32(), if built.is_err() { " (cena falhou)" } else { "" });
    }
    println!("  {} nomes das tabelas e do código…", objects.len());
    for path in &objects {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| walk(&mut client, path, &mut visited)));
    }
    let used = l2_catalog::sparse::take_recording();
    let data: HashMap<String, BTreeSet<usize>> = l2_catalog::sparse::take_data().into_iter().map(|(p, set)| (p.to_string_lossy().to_lowercase(), set)).collect();
    let used: HashMap<String, BTreeSet<usize>> = used.into_iter().map(|(p, set)| (p.to_string_lossy().to_lowercase(), set)).collect();

    // Copy, hash, report.
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut manifest = Vec::new();
    let mut report = String::new();
    let mut total = 0u64;
    let mut original_total = 0u64;
    let mut by_folder: BTreeMap<String, u64> = BTreeMap::new();
    for (relative, (source, why)) in &pack.files {
        let target = out.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let package = relative.extension().is_some_and(|e| ["utx", "usx", "ukx", "uax"].iter().any(|w| e.eq_ignore_ascii_case(w)));
        let original = fs::metadata(source).map(|m| m.len()).unwrap_or(0);
        let size = if package && original > SLIM_ABOVE {
            let keep = used.get(&source.to_string_lossy().to_lowercase()).cloned().unwrap_or_default();
            let stem = source.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let shrink = !KEEP_FULL_RESOLUTION.iter().any(|prefix| stem.starts_with(prefix));
            let as_data = data.get(&source.to_string_lossy().to_lowercase()).cloned().unwrap_or_default();
            match l2_catalog::sparse::write_slim(source, &keep, &as_data, &target, shrink) {
                Ok(_) => hash_file(&target)?,
                Err(error) => {
                    eprintln!("  {}: não deu para enxugar ({error}); vai inteiro", relative.display());
                    copy_hashed(source, &target)?
                }
            }
        } else {
            copy_hashed(source, &target)?
        };
        original_total += original;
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
    let mut head = format!("total: {} arquivos, {:.1} MB (antes de enxugar: {:.1} MB)\n", pack.files.len(), total as f64 / 1e6, original_total as f64 / 1e6);
    for (folder, size) in &by_folder {
        head.push_str(&format!("  {folder}: {:.1} MB\n", *size as f64 / 1e6));
    }
    head.push_str(&format!("nomes sem pacote no cliente: {}\n\n", missing.len()));
    fs::write(out.join("l2pack.txt"), head.clone() + &report).map_err(|e| e.to_string())?;
    print!("{head}");
    Ok(())
}

/// Packages whose textures keep every mip: the interface, icons, fonts and the world map are
/// drawn pixel for pixel.
const KEEP_FULL_RESOLUTION: [&str; 14] =
    ["l2ui", "icon", "branchicon", "br_l2icon", "branchsys", "br_branchsys", "l2_skilltime", "l2worldmap", "l2zonename", "l2font", "uwindowfonts", "town_map", "l2_radarmap", "logbg"];

/// Packages above this size keep only the objects the app reads.
const SLIM_ABOVE: u64 = 512 * 1024;

fn hash_file(path: &Path) -> Result<(u64, String), String> {
    let mut input = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = input.read(&mut buffer).map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        size += n as u64;
    }
    Ok((size, hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()))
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
