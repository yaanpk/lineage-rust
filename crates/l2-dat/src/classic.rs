//! Data tables of Classic clients (Lucera2 Legacy and other "Return of the Queen Ant"
//! era clients). Their `_Classic` tables no longer embed names: a mesh, texture or sound
//! is a 32 bit index into `L2GameDataName.dat`, a table of every such name.
//!
//! The record layouts were worked out from the files themselves: each reader here
//! consumes its table to the last byte (the 13 byte "SafePackage" footer aside).

use crate::chargrp::{BODY_PARTS_HIGH_FIVE, BodyPartHighFive, CharRowHighFive, HAIR_BLOCKS_HIGH_FIVE, HAIR_SLOTS_HIGH_FIVE, HAIR_STYLES_HIGH_FIVE, VOICE_GROUPS_HIGH_FIVE};
use crate::{DatReader, Error};

/// `L2GameDataName.dat`: a count, then that many length-prefixed UTF-16 names.
pub fn read_game_data_names(body: &[u8]) -> Result<Vec<String>, Error> {
    let mut r = DatReader::new(body);
    let count = r.u32()? as usize;
    let mut names = Vec::with_capacity(count.min(1 << 20));
    for _ in 0..count {
        names.push(r.unicode()?);
    }
    Ok(names)
}

/// Resolves name indices; "None" and out-of-range indices are an empty name.
pub struct Names<'a>(pub &'a [String]);

impl Names<'_> {
    pub fn get(&self, index: u32) -> String {
        match self.0.get(index as usize) {
            Some(name) if !name.eq_ignore_ascii_case("none") => name.clone(),
            _ => String::new(),
        }
    }

    fn read(&self, r: &mut DatReader<'_>) -> Result<String, Error> {
        Ok(self.get(r.u32()?))
    }

    /// A u32 count, then that many name indices.
    fn list(&self, r: &mut DatReader<'_>) -> Result<Vec<String>, Error> {
        let count = r.u32()?;
        (0..count).map(|_| self.read(r)).collect()
    }

    /// A compact-int count, then that many name indices.
    fn compact_list(&self, r: &mut DatReader<'_>) -> Result<Vec<String>, Error> {
        let count = r.count()?;
        (0..count).map(|_| self.read(r)).collect()
    }
}

const FOOTER_LEN: usize = 13;
const CHAR_ROWS: usize = 21;
const CHAR_HAIR_BLOCKS: usize = 11;
const CHAR_SLOTS: usize = 63;
/// Slots 54..58 hold the bare body: gloves, upper body, lower body, boots, the order
/// High Five uses for `body_parts`.
const CHAR_BODY_SLOT: usize = 54;
const CHAR_VOICE_GROUPS: usize = 17;

/// `Chargrp_Classic.dat`, read into the High Five row shape the renderer already knows.
pub fn read_chargrp(body: &[u8], names: &[String]) -> Result<Vec<CharRowHighFive>, Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let mut rows = Vec::with_capacity(CHAR_ROWS);
    for _ in 0..CHAR_ROWS {
        rows.push(char_row(&mut r, &names)?);
    }
    if r.remaining() > FOOTER_LEN {
        return Err(Error::Truncated(body.len() - r.remaining()));
    }
    rows.retain(|row| row.race != u32::MAX);
    Ok(rows)
}

fn char_row(r: &mut DatReader<'_>, names: &Names<'_>) -> Result<CharRowHighFive, Error> {
    let mut hair = vec![String::new(); HAIR_BLOCKS_HIGH_FIVE * HAIR_STYLES_HIGH_FIVE * HAIR_SLOTS_HIGH_FIVE];
    for block in 0..CHAR_HAIR_BLOCKS {
        for style in 0..HAIR_STYLES_HIGH_FIVE {
            for slot in 0..HAIR_SLOTS_HIGH_FIVE {
                let name = names.read(r)?;
                if block < HAIR_BLOCKS_HIGH_FIVE {
                    hair[(block * HAIR_STYLES_HIGH_FIVE + style) * HAIR_SLOTS_HIGH_FIVE + slot] = name;
                }
            }
        }
    }
    let face_meshes = names.list(r)?;
    let face_textures = names.list(r)?;
    names.list(r)?; // beard meshes
    names.list(r)?; // beard textures
    let mut body_parts: [BodyPartHighFive; BODY_PARTS_HIGH_FIVE] = Default::default();
    for slot in 0..CHAR_SLOTS {
        let meshes = names.list(r)?;
        let textures = names.list(r)?;
        names.list(r)?;
        names.list(r)?;
        let skip = r.u8()? as usize;
        r.skip(skip)?;
        let skip = r.u8()? as usize;
        r.skip(skip)?;
        for _ in 0..4 {
            names.list(r)?; // "global" underwear layer, drawn by newer clients only
        }
        if let Some(part) = slot.checked_sub(CHAR_BODY_SLOT).and_then(|i| body_parts.get_mut(i)) {
            part.meshes = meshes;
            part.textures = textures;
        }
    }
    let damage_effect = names.read(r)?;
    let walk_anim_frame = r.u32()?;
    let attack_sounds = names.compact_list(r)?;
    let defense_sounds = names.compact_list(r)?;
    let damage_sounds = names.compact_list(r)?;
    let mut voice_sounds: [Vec<String>; VOICE_GROUPS_HIGH_FIVE] = Default::default();
    for group in 0..CHAR_VOICE_GROUPS {
        let sounds = names.list(r)?;
        if let Some(slot) = voice_sounds.get_mut(group) {
            *slot = sounds;
        }
    }
    let unknown = r.u32()?;
    r.skip(4 * unknown as usize)?;
    let voice_extra = r.u32()?;
    let name = r.ascf()?;
    let race = r.u32()?;
    let class_id = r.u32()?;
    let sex = r.u32()?;
    let extra_names = [names.list(r)?, names.list(r)?];
    Ok(CharRowHighFive {
        hair,
        face_meshes,
        face_textures,
        body_parts,
        damage_effect,
        walk_anim_frame,
        attack_sounds,
        defense_sounds,
        damage_sounds,
        voice_sounds,
        voice_extra,
        name,
        race,
        class_id,
        sex,
        extra_names,
    })
}

/// `Npcgrp_Classic.dat` (Grand Crusade layout): a count, then one record per NPC.
pub fn read_npcgrp(body: &[u8], names: &[String]) -> Result<Vec<crate::npcgrp::Npc>, Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let count = r.u32()?;
    let mut npcs = Vec::with_capacity((count as usize).min(1 << 16));
    for _ in 0..count {
        npcs.push(npc(&mut r, &names)?);
    }
    if r.remaining() > FOOTER_LEN {
        return Err(Error::Truncated(body.len() - r.remaining()));
    }
    Ok(npcs)
}

fn npc(r: &mut DatReader<'_>, names: &Names<'_>) -> Result<crate::npcgrp::Npc, Error> {
    let id = u32::from(r.u16()?);
    let class = names.read(r)?;
    let mesh = names.read(r)?;
    let textures = names.compact_list(r)?;
    let textures2 = names.list(r)?;
    let skills = (0..r.count()?).map(|_| r.u16().map(u32::from)).collect::<Result<Vec<_>, _>>()?;
    let speed = r.f32()?;
    let attack_sounds = names.compact_list(r)?;
    let defense_sounds = names.compact_list(r)?;
    let damage_sounds = names.compact_list(r)?;
    for _ in 0..r.count()? {
        names.read(r)?; // decoration effect
        r.f32()?; // and its scale
    }
    for _ in 0..r.count()? {
        r.u16()?; // quest
        r.u8()?; // quest step
    }
    let effect = names.read(r)?;
    let sound_volume = f32::from(r.u8()?);
    let sound_radius = f32::from(r.u8()?);
    let sound_random = f32::from(r.u8()?);
    r.u8()?; // social
    let shows_bars = u32::from(r.u8()?);
    names.list(r)?; // dialog sounds
    r.skip(4)?; // silhouette, summon sort / max count / grade
    r.f32()?; // draw scale
    r.f32()?; // zoom-in camera
    names.read(r)?; // icon
    r.u8()?; // sound priority
    r.skip(4)?; // ground high / low
    r.skip(4 * 4)?; // collision radius ×2, height ×2
    r.skip(4 * 3)?; // right hand, left hand, chest items
    r.skip(8 * 2)?; // original HP, MP
    r.u16()?; // npc type
    Ok(crate::npcgrp::Npc {
        id,
        class,
        mesh,
        textures,
        textures2,
        speed,
        effect,
        level_min: 0,
        level_max: 0,
        attack_sounds,
        defense_sounds,
        damage_sounds,
        sound_radius,
        sound_volume,
        sound_random,
        skills,
        shows_bars,
    })
}

/// `ItemName_Classic-*.dat` (Homunculus 2 layout). Only the item records are kept; the
/// macro and "item ex" sections after them are not needed.
pub fn read_itemname(body: &[u8], names: &[String]) -> Result<Vec<crate::itemname::ItemName>, Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let count = r.u32()?;
    let mut items = Vec::with_capacity((count as usize).min(1 << 17));
    for _ in 0..count {
        let id = r.u32()?;
        let name = names.read(&mut r)?;
        let add_name = r.ascf()?;
        let description = r.ascf()?;
        let popup = i32::from(r.u16()? as i16);
        r.ascf()?; // default action
        r.u32()?; // use order
        r.u16()?; // name class
        r.u8()?; // color
        r.skip(4 * 4)?; // tooltip textures
        r.skip(7)?; // trade, drop, destruct, private store, keep type, npc trade, commission
        r.u32()?; // enchant bless
        r.skip(8)?; // delete date
        for _ in 0..r.count()? {
            r.skip(4 * 3 + 1)?; // created item: class id, count, enchant, mark
        }
        r.u8()?; // sort order
        items.push(crate::itemname::ItemName { id, name, add_name, description, popup });
    }
    Ok(items)
}

/// Classic body part codes (`bodypart_v2_type`: jewels, artifacts and agathions were
/// inserted before the armor slots) mapped back to the High Five codes the renderer uses.
/// `SkillName_Classic-<lang>.dat`: a text pool (compact count of ASCF text + u32 key),
/// then rows of u32 id, u8 level, u16 sub level and seven u32 keys into that pool
/// (name, description, its parameters, enchant name/description and parameters).
pub fn read_skillname(body: &[u8]) -> Result<Vec<crate::skillname::SkillName>, Error> {
    let mut r = DatReader::new(body);
    let pool_len = r.count()?;
    let mut pool = std::collections::HashMap::with_capacity(pool_len.min(1 << 20));
    for _ in 0..pool_len {
        let text = r.ascf()?;
        let key = r.u32()?;
        pool.insert(key, text);
    }
    let text = |key: u32| pool.get(&key).cloned().unwrap_or_default();
    let rows = r.u32()? as usize;
    let mut out = Vec::with_capacity(rows.min(1 << 20));
    for _ in 0..rows {
        let id = r.u32()?;
        let level = u32::from(r.u8()?);
        let _sub_level = r.u16()?;
        let name = text(r.u32()?);
        let description = text(r.u32()?);
        let desc_add1 = text(r.u32()?);
        let _enchant_name = r.u32()?;
        let _enchant_name_param = r.u32()?;
        let _enchant_desc = r.u32()?;
        let _enchant_desc_param = r.u32()?;
        out.push(crate::skillname::SkillName { id, level, name, description, desc_add1, desc_add2: String::new() });
    }
    Ok(out)
}

/// Every skill level of `Skillgrp_Classic.dat` as the High Five-shaped row the rest of the client
/// uses: cast style, hit time, animation and visual effect drive the casting animation.
pub fn read_skillgrp(body: &[u8], names: &[String]) -> Result<Vec<crate::skillgrp::Skill>, Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let rows = r.u32()? as usize;
    let mut out = Vec::with_capacity(rows.min(1 << 20));
    for _ in 0..rows {
        let id = r.u32()?;
        let level = u32::from(r.u8()?);
        r.u16()?; // sub level
        let icon_type = r.u8()?;
        r.u8()?; // icon hide
        let magic_type = r.u8()?;
        let oper_type = r.u8()?;
        let mp_consume = u32::from(r.u16()?);
        let cast_range = r.i32()?;
        let cast_style = u32::from(r.u8()?);
        let hit_time = r.f32()?;
        r.f32()?; // cool time
        r.f32()?; // reuse delay
        r.u32()?; // effect point
        let is_magic = i32::from(r.u8()?);
        r.u32()?; // origin skill
        r.u8()?; // is double
        let animations = names.list(&mut r)?;
        let visual_effect = names.read(&mut r)?;
        let icon = names.read(&mut r)?;
        r.u32()?; // icon panel
        r.u8()?; // debuff
        r.u8()?; // resist cast
        let enchant_level = r.u8()?;
        r.u32()?; // enchant icon
        let hp_consume = u32::from(r.u16()?);
        let rumble_self = i32::from(r.u8()? as i8);
        let rumble_target = i32::from(r.u8()? as i8);
        r.skip(12)?; // level hide, dp, energy
        r.u8()?; // db delete
        r.u32()?; // abnormal time
        r.skip(3)?; // trait, target type, affect scope
        let _ = magic_type;
        out.push(crate::skillgrp::Skill {
            id,
            level,
            icon_type: Some(u32::from(icon_type)),
            oper_type: u32::from(oper_type),
            mp_consume,
            cast_range,
            cast_style,
            hit_time,
            is_magic,
            ani_char: animations.into_iter().next().unwrap_or_default(),
            visual_effect,
            icon,
            extra_eff: 0,
            is_ench: u32::from(enchant_level),
            ench_skill_id: 0,
            hp_consume,
            rumble_self,
            rumble_target,
        });
    }
    Ok(out)
}

/// Icon of each skill level in `Skillgrp_Classic.dat` (the "Return of the Queen Ant" layout).
pub fn read_skillgrp_icons(body: &[u8], names: &[String]) -> Result<std::collections::HashMap<(u32, u32), String>, Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let rows = r.u32()? as usize;
    let mut icons = std::collections::HashMap::with_capacity(rows.min(1 << 20));
    for _ in 0..rows {
        let id = r.u32()?;
        let level = u32::from(r.u8()?);
        r.u16()?; // sub level
        r.skip(4)?; // icon type, icon hide, magic type, operate type
        r.u16()?; // mp
        r.u32()?; // cast range
        r.u8()?; // cast style
        r.skip(12)?; // hit, cool and reuse times
        r.u32()?; // effect point
        r.u8()?; // is magic
        r.u32()?; // origin skill
        r.u8()?; // is double
        let animations = r.u32()? as usize;
        r.skip(4 * animations)?;
        r.u32()?; // visual effect
        let icon = names.read(&mut r)?;
        r.u32()?; // icon panel
        r.skip(3)?; // debuff, resist cast, enchant level
        r.u32()?; // enchant icon
        r.u16()?; // hp
        r.skip(2)?; // rumble
        r.skip(12)?; // level hide, dp, energy
        r.u8()?; // db delete
        r.u32()?; // abnormal time
        r.skip(3)?; // trait, target type, affect scope
        if !icon.is_empty() {
            icons.entry((id, level)).or_insert(icon);
        }
    }
    Ok(icons)
}

pub fn body_part(classic: u8) -> u32 {
    use crate::armorgrp::body_part as h5;
    match classic {
        0..=6 => u32::from(classic),
        7 => h5::LRHAND,
        8 => h5::ONEPIECE,
        9 => h5::ALLDRESS,
        10 | 59 | 60 => h5::HAIR,
        54 => h5::GLOVES,
        55 => h5::CHEST,
        56 => h5::LEGS,
        57 => h5::FEET,
        58 => h5::BACK,
        61 => h5::RHAND,
        62 | 63 => h5::LHAND,
        other => 100 + u32::from(other),
    }
}

/// The record start shared by `Weapongrp`, `Armorgrp` and `EtcItemgrp` in Classic clients.
struct ClassicItemHead {
    tag: u8,
    id: u32,
    drop: crate::armorgrp::ItemDrop,
    icons: [String; crate::armorgrp::ICONS],
    weight: u32,
    crystallizable: bool,
}

fn item_head(r: &mut DatReader<'_>, names: &Names<'_>) -> Result<ClassicItemHead, Error> {
    let tag = r.u8()?;
    let id = r.u32()?;
    let mut drop = crate::armorgrp::ItemDrop {
        style: u32::from(r.u8()?),
        parameter_14: u32::from(r.u8()?),
        radius: u32::from(r.u8()?),
        height: u32::from(r.u8()?),
        ..Default::default()
    };
    for index in 0..usize::from(r.u8()?) {
        let mesh = names.read(r)?;
        let textures = (0..r.u8()?).map(|_| names.read(r)).collect::<Result<Vec<_>, _>>()?;
        if let Some(slot) = drop.meshes.get_mut(index) {
            *slot = mesh;
        }
        if let (Some(slot), Some(texture)) = (drop.materials.get_mut(index), textures.into_iter().next()) {
            *slot = texture;
        }
    }
    let mut icons: [String; crate::armorgrp::ICONS] = Default::default();
    for icon in &mut icons {
        *icon = names.read(r)?;
    }
    r.u16()?; // durability
    let weight = u32::from(r.u16()?);
    r.u8()?; // material
    let crystallizable = r.u8()? != 0;
    let quests = usize::from(r.u8()?);
    r.skip(2 * quests)?;
    r.u8()?; // color
    r.u8()?; // is attribution
    r.u16()?; // property params
    names.read(r)?; // icon panel
    names.read(r)?; // complete item drop sound
    r.u8()?; // inventory type
    Ok(ClassicItemHead { tag, id, drop, icons, weight, crystallizable })
}

fn icon(head: &ClassicItemHead, kind: crate::itemicons::ItemKind) -> crate::itemicons::ItemIcon {
    crate::itemicons::ItemIcon { id: head.id, kind, drop: head.drop.clone(), icons: head.icons.clone(), weight: head.weight, type1: u32::from(head.tag) }
}

/// A u8 count, then that many name indices.
fn byte_list(r: &mut DatReader<'_>, names: &Names<'_>) -> Result<Vec<String>, Error> {
    let count = r.u8()?;
    (0..count).map(|_| names.read(r)).collect()
}

fn check_end(body: &[u8], r: &DatReader<'_>) -> Result<(), Error> {
    if r.remaining() > FOOTER_LEN {
        return Err(Error::Truncated(body.len() - r.remaining()));
    }
    Ok(())
}

/// `Weapongrp_Classic.dat` (Helios layout).
pub fn read_weapongrp(body: &[u8], names: &[String]) -> Result<(Vec<crate::weapongrp::Weapon>, Vec<crate::itemicons::ItemIcon>), Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let count = r.u32()?;
    let (mut weapons, mut icons) = (Vec::new(), Vec::new());
    for _ in 0..count {
        let head = item_head(&mut r, &names)?;
        let body_part = body_part(r.u8()?);
        let handness = u32::from(r.u8()?);
        let mesh_count = r.u8()?;
        let meshes = (0..mesh_count).map(|_| names.read(&mut r)).collect::<Result<Vec<_>, _>>()?;
        r.skip(usize::from(mesh_count))?;
        let textures = byte_list(&mut r, &names)?;
        let attack_sounds = byte_list(&mut r, &names)?;
        let drop_sound = names.read(&mut r)?;
        let equip_sound = names.read(&mut r)?;
        names.read(&mut r)?; // effect
        r.u8()?; // random damage
        let weapon_type = u32::from(r.u8()?);
        let crystal = i32::from(r.u8()?);
        r.skip(3)?; // mp consume, soulshots, spiritshots
        let curvature = u32::from(r.u16()?);
        r.u8()?;
        // A flag here (1 on hero weapons), where the older tables keep -1 for "none".
        let hero_weapon = match r.u8()? { 0 => -1, flag => i32::from(flag) };
        r.u8()?; // magic weapon
        r.f32()?; // Ertheia fist scale
        r.u16()?;
        let mut enchant_meshes = Vec::new();
        for _ in 0..r.u8()? {
            let name = names.read(&mut r)?;
            // Scale, offset, then five vectors the PC uses for its newer glow styles.
            let mut v = [[0.0f32; 3]; 7];
            for vector in &mut v {
                *vector = [r.f32()?, r.f32()?, r.f32()?];
            }
            enchant_meshes.push(crate::weapongrp::EnchantMesh { name, vector_124: v[0], vector_154: v[1] });
        }
        r.skip(6)?; // variation effect types
        for _ in 0..r.u8()? {
            names.read(&mut r)?;
        }
        r.skip(2)?; // ensoul slots
        icons.push(icon(&head, crate::itemicons::ItemKind::Weapon));
        weapons.push(crate::weapongrp::Weapon {
            id: head.id,
            drop_sound,
            equip_sound,
            attack_sounds,
            body_part,
            handness,
            meshes,
            textures,
            weapon_type,
            attributes_cc: [0; 3],
            attributes_dc: [crystal, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            curvature,
            sub_mesh_skipped: false,
            crest_texture: 0,
            hero_weapon,
            effects: Vec::new(),
            enchant_meshes,
            crystallizable: head.crystallizable,
        });
    }
    check_end(body, &r)?;
    Ok((weapons, icons))
}

/// Mesh set of one race in `Armorgrp_Classic.dat`: u8 count of meshes, u8 count of textures.
fn armor_meshes(r: &mut DatReader<'_>, names: &Names<'_>) -> Result<(Vec<String>, Vec<String>), Error> {
    Ok((byte_list(r, names)?, byte_list(r, names)?))
}

/// The "add" set: each mesh carries a u16, and the set ends with an effect name.
fn armor_extra(r: &mut DatReader<'_>, names: &Names<'_>) -> Result<(Vec<String>, Vec<String>), Error> {
    let count = r.u8()?;
    let mut meshes = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        meshes.push(names.read(r)?);
        r.u16()?;
    }
    let textures = byte_list(r, names)?;
    names.read(r)?;
    Ok((meshes, textures))
}

/// Race and sex rows of `Armorgrp_Classic.dat`, in the Classic chargrp's row order.
const ARMOR_ROWS: usize = 20;

/// `Armorgrp_Classic.dat` (Return of the Queen Ant layout).
pub fn read_armorgrp(body: &[u8], names: &[String]) -> Result<(Vec<crate::armorgrp::Armor>, Vec<crate::itemicons::ItemIcon>), Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let count = r.u32()?;
    let (mut armors, mut icons) = (Vec::new(), Vec::new());
    for _ in 0..count {
        let head = item_head(&mut r, &names)?;
        let body_part = body_part(r.u8()?);
        let mut rows = Vec::with_capacity(ARMOR_ROWS);
        for _ in 0..ARMOR_ROWS {
            let (meshes, textures) = armor_meshes(&mut r, &names)?;
            let (ex_meshes, ex_textures) = armor_extra(&mut r, &names)?;
            rows.push(crate::armorgrp::ArmorRow { meshes, textures, ex_meshes, ex_textures });
        }
        let (npc_meshes, npc_textures) = armor_meshes(&mut r, &names)?;
        armor_extra(&mut r, &names)?;
        let damage_effect = names.read(&mut r)?;
        let boots_sounds = byte_list(&mut r, &names)?;
        let drop_sound = names.read(&mut r)?;
        let equip_sound = names.read(&mut r)?;
        r.u32()?;
        r.u8()?;
        r.u8()?; // armor type
        let crystal = i32::from(r.u8()?);
        r.skip(4)?; // mp bonus, hide mask
        r.skip(3)?; // underwear parts, full armor enchant effect
        icons.push(icon(&head, crate::itemicons::ItemKind::Armor));
        armors.push(crate::armorgrp::Armor {
            id: head.id,
            drop_sound,
            equip_sound,
            boots_sounds,
            body_part,
            rows,
            npc_meshes,
            npc_textures,
            damage_effect,
            attributes_58c: [0, crystal, 0, 0, 0, 0],
            crystallizable: head.crystallizable,
        });
    }
    check_end(body, &r)?;
    Ok((armors, icons))
}

/// `EtcItemgrp_Classic.dat` (Helios layout).
pub fn read_etcitemgrp(body: &[u8], names: &[String]) -> Result<(Vec<crate::etcitemgrp::EtcItem>, Vec<crate::itemicons::ItemIcon>), Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let count = r.u32()?;
    let (mut items, mut icons) = (Vec::new(), Vec::new());
    for _ in 0..count {
        let head = item_head(&mut r, &names)?;
        let meshes = byte_list(&mut r, &names)?;
        let textures = byte_list(&mut r, &names)?;
        let item_sound = names.read(&mut r)?;
        let equip_sound = names.read(&mut r)?;
        let stackable = u32::from(r.u8()?);
        let family = r.u32()?;
        let grade = u32::from(r.u8()?);
        icons.push(icon(&head, crate::itemicons::ItemKind::Etc));
        items.push(crate::etcitemgrp::EtcItem {
            id: head.id,
            icons: head.icons.clone(),
            weight: head.weight,
            type1: u32::from(head.tag),
            meshes,
            textures,
            item_sound,
            equip_sound,
            stackable,
            family,
            grade,
            crystallizable: head.crystallizable,
        });
    }
    check_end(body, &r)?;
    Ok((items, icons))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct W(Vec<u8>);
    impl W {
        fn u32(&mut self, v: u32) -> &mut Self {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        fn u8(&mut self, v: u8) -> &mut Self {
            self.0.push(v);
            self
        }
        fn list(&mut self, items: &[u32]) -> &mut Self {
            self.u32(items.len() as u32);
            for &i in items {
                self.u32(i);
            }
            self
        }
    }

    /// One row as the client writes it; names index into ["None", "Dwarf.MDwarf_m001_u", ...].
    fn row(w: &mut W, race: u32, class_id: u32, sex: u32) {
        for i in 0..CHAR_HAIR_BLOCKS * HAIR_STYLES_HIGH_FIVE * HAIR_SLOTS_HIGH_FIVE {
            w.u32(if i == 2 { 3 } else { 0 });
        }
        w.list(&[4]).list(&[5]).list(&[]).list(&[]);
        for slot in 0..CHAR_SLOTS {
            if slot == 55 {
                w.list(&[1]).list(&[2]);
            } else {
                w.list(&[]).list(&[]);
            }
            w.list(&[]).list(&[]).u8(1).u8(9).u8(0);
            for _ in 0..4 {
                w.list(&[]);
            }
        }
        w.u32(6).u32(12);
        w.u8(1).u32(7).u8(0).u8(0);
        for group in 0..CHAR_VOICE_GROUPS {
            w.list(if group == 0 { &[7] } else { &[] });
        }
        w.list(&[0, 0]).u32(0);
        w.u8(4).0.extend_from_slice(b"Row\0");
        w.u32(race).u32(class_id).u32(sex).list(&[]).list(&[]);
    }

    fn names() -> Vec<String> {
        ["None", "Dwarf.MDwarf_m001_u", "MDwarf.MDwarf_m001_t02_u", "Dwarf.MDwarf_m000_m00_bh", "Dwarf.MDwarf_m000_f", "MDwarf.MDwarf_m000_t00_f", "LineageEffect.p_u002_a", "ChrSound.MDwarf_1H_Atk_1"]
            .map(String::from)
            .to_vec()
    }

    #[test]
    fn reads_rows_and_drops_the_terminator() {
        let mut w = W(Vec::new());
        for i in 0..CHAR_ROWS as u32 - 1 {
            row(&mut w, 4, 53 + i, i % 2);
        }
        row(&mut w, u32::MAX, u32::MAX, u32::MAX);
        w.0.extend_from_slice(&[0; FOOTER_LEN]);
        let rows = read_chargrp(&w.0, &names()).unwrap();
        assert_eq!(rows.len(), CHAR_ROWS - 1);
        let dwarf = &rows[0];
        assert_eq!((dwarf.race, dwarf.class_id, dwarf.sex), (4, 53, 0));
        assert_eq!(dwarf.body_parts[1].meshes, ["Dwarf.MDwarf_m001_u"]);
        assert_eq!(dwarf.body_parts[1].textures, ["MDwarf.MDwarf_m001_t02_u"]);
        assert!(dwarf.body_parts[0].meshes.is_empty());
        assert_eq!(dwarf.hair(0, 0, 2), Some("Dwarf.MDwarf_m000_m00_bh"));
        assert_eq!(dwarf.hair(0, 0, 0), None);
        assert_eq!(dwarf.face_meshes, ["Dwarf.MDwarf_m000_f"]);
        assert_eq!(dwarf.damage_effect, "LineageEffect.p_u002_a");
        assert_eq!(dwarf.attack_sounds, ["ChrSound.MDwarf_1H_Atk_1"]);
        assert_eq!(dwarf.voice_sounds[0], ["ChrSound.MDwarf_1H_Atk_1"]);
        assert_eq!(dwarf.name, "Row");
    }

    #[test]
    fn truncated_table_is_an_error() {
        let mut w = W(Vec::new());
        row(&mut w, 4, 53, 0);
        assert!(read_chargrp(&w.0, &names()).is_err());
    }
}

/// `ActionName_Classic`: per action the id, type, a byte category, the classes, the name, the
/// icon and alternate icon (name indices), the description, two bytes and the command (an
/// index too).
pub fn read_actionname(body: &[u8], names: &[String]) -> Result<Vec<crate::actionname::Action>, Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let rows = r.u32()? as usize;
    let mut out = Vec::with_capacity(rows.min(1 << 16));
    for _ in 0..rows {
        let id = r.u32()?;
        let kind = r.i32()?;
        let category = u32::from(r.u8()?);
        let count = r.count()?;
        let category2 = (0..count).map(|_| r.i32()).collect::<Result<Vec<_>, _>>()?;
        let name = r.ascf()?;
        let icon = names.read(&mut r)?;
        let _icon_ex = r.u32()?;
        let desc = r.ascf()?;
        let _toggle_group = r.u8()?;
        let _automatic = r.u8()?;
        let cmd = names.read(&mut r)?;
        out.push(crate::actionname::Action { id, kind, category, category2, cmd, icon, name, desc });
    }
    Ok(out)
}

/// Where a raid boss lives, from `RaidData_Classic-*.dat`: the PC map's raid boss list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaidSpot {
    pub npc_id: u32,
    pub level: u32,
    pub position: [f32; 3],
}

/// `RaidData_Classic-*.dat`: rows of u32 index, npc id, level, area, then the position as three
/// floats and a tail of flags whose length varies; each row is found by its running index.
pub fn read_raid_data(body: &[u8]) -> Result<Vec<RaidSpot>, Error> {
    let u32_at = |o: usize| body.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let f32_at = |o: usize| u32_at(o).map(f32::from_bits);
    let count = u32_at(0).ok_or(Error::Truncated(0))? as usize;
    let mut out = Vec::with_capacity(count.min(4096));
    let mut o = 4;
    let mut index = u32_at(o).unwrap_or(0);
    while out.len() < count {
        let (Some(npc_id), Some(level), Some(x), Some(y), Some(z)) = (u32_at(o + 4), u32_at(o + 8), f32_at(o + 16), f32_at(o + 20), f32_at(o + 24)) else { break };
        out.push(RaidSpot { npc_id, level, position: [x, y, z] });
        // The next row starts where a slightly larger index is (the file skips some), a few
        // dozen bytes on.
        let found = (o + 28..(o + 28 + 160).min(body.len().saturating_sub(8))).find_map(|p| {
            let next = u32_at(p)?;
            (next > index && next <= index + 16 && u32_at(p + 4).is_some_and(|id| (1_000..100_000).contains(&id))).then_some((p, next))
        });
        match found {
            Some((p, next)) => {
                o = p;
                index = next;
            }
            None => break,
        }
    }
    Ok(out)
}

/// `Hennagrp_Classic-eu.dat`: symbol, dye item, name, icon (a name index), description, the
/// short effect line, then two numbers.
pub fn read_hennagrp(body: &[u8], names: &[String]) -> Result<Vec<crate::hennagrp::HennaGrp>, Error> {
    let names = Names(names);
    let mut r = DatReader::new(body);
    let count = r.u32()?;
    let mut rows = Vec::new();
    for _ in 0..count {
        let symbol_id = r.u32()?;
        let dye_item_id = r.u32()?;
        let name = r.ascf()?;
        let icon = names.read(&mut r)?;
        let description = r.ascf()?;
        let add_name = r.ascf()?;
        r.u32()?;
        r.u32()?;
        rows.push(crate::hennagrp::HennaGrp { symbol_id, dye_item_id, name, icon, description, add_name });
    }
    check_end(body, &r)?;
    Ok(rows)
}
