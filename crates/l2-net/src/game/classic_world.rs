//! In-world packets of L2JMobius Classic 3.5 (protocol 286/306).
//!
//! `UserInfo` (0x32) is a component packet: a 4 byte mask says which of 28 blocks follow,
//! and every block but the first and the last starts with its own size (the 2 size bytes
//! included). The server sends every block after `EnterWorld` and later only the blocks
//! that changed, so the reader folds each packet into the state it already has.
//! Block order and contents come from `UserInfo.writeImpl` and the `UserInfoType` enum.

use super::packets::{DeleteObject, NpcInfo, PAPERDOLL_SLOTS, PaperdollSlot, UserInfoHead, UserSocial, UserStats};
use crate::wire::{Reader, Result, WireError};

pub const OP_USER_INFO: u8 = 0x32;

/// `UserInfoType` ordinals, in the order the blocks are written.
pub mod block {
    pub const RELATION: usize = 0;
    pub const BASIC_INFO: usize = 1;
    pub const BASE_STATS: usize = 2;
    pub const MAX_HPCPMP: usize = 3;
    pub const CURRENT_HPMPCP_EXP_SP: usize = 4;
    pub const ENCHANT_LEVEL: usize = 5;
    pub const APPEARANCE: usize = 6;
    pub const STATUS: usize = 7;
    pub const STATS: usize = 8;
    pub const ELEMENTALS: usize = 9;
    pub const POSITION: usize = 10;
    pub const SPEED: usize = 11;
    pub const MULTIPLIER: usize = 12;
    pub const COL_RADIUS_HEIGHT: usize = 13;
    pub const ATK_ELEMENTAL: usize = 14;
    pub const CLAN: usize = 15;
    pub const SOCIAL: usize = 16;
    pub const VITA_FAME: usize = 17;
    pub const SLOTS: usize = 18;
    pub const MOVEMENTS: usize = 19;
    pub const COLOR: usize = 20;
    pub const INVENTORY_LIMIT: usize = 21;
    pub const TRUE_HERO: usize = 22;
    pub const ATT_SPIRITS: usize = 23;
    pub const RANKING: usize = 24;
    pub const STAT_POINTS: usize = 25;
    pub const STAT_ABILITIES: usize = 26;
    /// Last block, written without a size: it is never followed by another one.
    pub const ELIXIR_USED: usize = 27;
    pub const COUNT: usize = 28;
}

/// The player as the Classic `UserInfo` packets have described it so far.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassicUser {
    pub head: UserInfoHead,
    pub exp: i64,
    pub sp: i64,
    pub exp_percent: f64,
    pub vitality: i32,
    pub base_class_id: i32,
    pub title_color: i32,
    pub running: bool,
    pub pvp_kills: i32,
    pub relation: i32,
    /// Blocks seen at least once: the head is only complete once BASIC_INFO and POSITION came.
    pub seen: u32,
}

impl ClassicUser {
    pub fn new(object_id: i32) -> Self {
        Self {
            head: blank_head(object_id),
            exp: 0,
            sp: 0,
            exp_percent: 0.0,
            vitality: 0,
            base_class_id: 0,
            title_color: 0,
            running: true,
            pvp_kills: 0,
            relation: 0,
            seen: 0,
        }
    }

    /// Has the player's identity and position arrived, so the world can be shown?
    pub fn is_complete(&self) -> bool {
        let needed = (1 << block::BASIC_INFO) | (1 << block::POSITION);
        self.seen & needed == needed
    }
}

/// Is block `index` present in the 4 byte mask? Bit 0x80 of byte 0 is block 0.
pub fn mask_has(mask: &[u8], index: usize) -> bool {
    mask.get(index >> 3).is_some_and(|byte| byte & (0x80 >> (index & 7)) != 0)
}

/// Reads one `UserInfo` and folds it into `previous` (or a fresh player for a new object).
pub fn read_user_info(body: &[u8], previous: Option<&ClassicUser>) -> Result<ClassicUser> {
    let mut r = Reader::new(body);
    if r.read_c()? != OP_USER_INFO {
        return Err(WireError::Short);
    }
    let object_id = r.read_d()?;
    let _init_size = r.read_d()?;
    let block_count = usize::from(r.read_h()?);
    let mask = r.read_b(block_count.div_ceil(8))?.to_vec();
    let mut user = match previous {
        Some(user) if user.head.object_id == object_id => user.clone(),
        _ => ClassicUser::new(object_id),
    };
    for index in 0..block_count.min(block::COUNT) {
        if !mask_has(&mask, index) {
            continue;
        }
        match index {
            block::RELATION => user.relation = r.read_d()?,
            block::ELIXIR_USED => break,
            _ => {
                let size = usize::from(r.read_h()?);
                let content = r.read_b(size.checked_sub(2).ok_or(WireError::Short)?)?;
                apply_block(&mut user, index, content)?;
            }
        }
        user.seen |= 1 << index;
    }
    Ok(user)
}

fn apply_block(user: &mut ClassicUser, index: usize, content: &[u8]) -> Result<()> {
    let mut r = Reader::new(content);
    let head = &mut user.head;
    match index {
        block::BASIC_INFO => {
            head.name = read_sized_string(&mut r)?;
            head.builder_level = i32::from(r.read_c()?);
            head.race = i32::from(r.read_c()?);
            head.sex = i32::from(r.read_c()?);
            user.base_class_id = r.read_d()?;
            head.class_id = r.read_d()?;
            head.level = r.read_d()?;
        }
        block::BASE_STATS => {
            let stats = &mut head.stats;
            stats.str_ = i32::from(r.read_h()?);
            stats.dex = i32::from(r.read_h()?);
            stats.con = i32::from(r.read_h()?);
            stats.int_ = i32::from(r.read_h()?);
            stats.wit = i32::from(r.read_h()?);
            stats.men = i32::from(r.read_h()?);
        }
        block::MAX_HPCPMP => {
            head.max_hp = r.read_d()?;
            head.max_mp = r.read_d()?;
            head.max_cp = r.read_d()?;
        }
        block::CURRENT_HPMPCP_EXP_SP => {
            head.hp = r.read_d()?;
            head.mp = r.read_d()?;
            head.cp = r.read_d()?;
            user.sp = r.read_q()?;
            user.exp = r.read_q()?;
            user.exp_percent = r.read_f()?;
            head.stats.sp = i32::try_from(user.sp).unwrap_or(i32::MAX);
            head.exp = i32::try_from(user.exp).unwrap_or(i32::MAX);
        }
        block::ENCHANT_LEVEL => head.enchant_effect = r.read_c()?,
        block::APPEARANCE => {
            head.hair_style = r.read_d()?;
            head.hair_color = r.read_d()?;
            head.face = r.read_d()?;
        }
        block::STATUS => {
            head.social.mount_type = r.read_c()?;
            head.social.private_store = r.read_c()?;
            head.social.dwarven_craft = r.read_c()? != 0;
        }
        block::STATS => {
            r.read_h()?; // weapon type flag
            let stats = &mut head.stats;
            stats.p_atk = r.read_d()?;
            stats.atk_spd = r.read_d()?;
            stats.p_def = r.read_d()?;
            stats.evasion = r.read_d()?;
            stats.accuracy = r.read_d()?;
            stats.critical = r.read_d()?;
            stats.m_atk = r.read_d()?;
            stats.cast_spd = r.read_d()?;
            r.read_d()?; // physical attack speed again
            r.read_d()?; // magic evasion
            stats.m_def = r.read_d()?;
        }
        block::POSITION => {
            head.x = r.read_d()?;
            head.y = r.read_d()?;
            head.z = r.read_d()?;
        }
        block::SPEED => {
            head.run_speed = i32::from(r.read_h()?);
            head.walk_speed = i32::from(r.read_h()?);
            head.swim_run_speed = i32::from(r.read_h()?);
            head.swim_walk_speed = i32::from(r.read_h()?);
        }
        block::MULTIPLIER => {
            head.speed_multiplier = r.read_f()?;
            head.attack_speed_multiplier = r.read_f()?;
        }
        block::COL_RADIUS_HEIGHT => {
            head.collision_radius = r.read_f()?;
            head.collision_height = r.read_f()?;
        }
        block::CLAN => {
            head.title = read_sized_string(&mut r)?;
            r.read_h()?; // pledge type
            head.social.clan_id = r.read_d()?;
            r.read_d()?; // large crest
            head.social.clan_crest_id = r.read_d()?;
            r.read_d()?; // clan privileges
            r.read_c()?; // clan leader
            head.social.ally_id = r.read_d()?;
            head.social.ally_crest_id = r.read_d()?;
        }
        block::SOCIAL => {
            head.pvp_flag = i32::from(r.read_c()?);
            head.karma = r.read_d()?;
            r.read_c()?; // noble
            r.read_c()?; // hero
            r.read_c()?; // pledge class
            head.social.pk_kills = r.read_d()?;
            user.pvp_kills = r.read_d()?;
        }
        block::VITA_FAME => user.vitality = r.read_d()?,
        block::MOVEMENTS => {
            r.read_c()?;
            user.running = r.read_c()? != 0;
        }
        block::COLOR => {
            head.name_color = r.read_d()?;
            user.title_color = r.read_d()?;
        }
        block::INVENTORY_LIMIT => {
            r.read_h()?;
            r.read_h()?;
            head.inventory_limit = i32::from(r.read_h()?);
        }
        _ => {}
    }
    Ok(())
}

pub const OP_NPC_INFO: u8 = 0x0c;

/// `NpcInfoType` mask indices (the enum's own mask values, with gaps).
pub mod npc_block {
    pub const ID: usize = 0x00;
    pub const ATTACKABLE: usize = 0x01;
    pub const RELATIONS: usize = 0x02;
    pub const NAME: usize = 0x03;
    pub const POSITION: usize = 0x04;
    pub const HEADING: usize = 0x05;
    pub const VEHICLE_ID: usize = 0x06;
    pub const ATK_CAST_SPEED: usize = 0x07;
    pub const SPEED_MULTIPLIER: usize = 0x08;
    pub const EQUIPPED: usize = 0x09;
    pub const STOP_MODE: usize = 0x0a;
    pub const MOVE_MODE: usize = 0x0b;
    pub const SWIM_OR_FLY: usize = 0x0e;
    pub const TEAM: usize = 0x0f;
    pub const ENCHANT: usize = 0x10;
    pub const FLYING: usize = 0x11;
    pub const CLONE: usize = 0x12;
    pub const PET_EVOLUTION_ID: usize = 0x13;
    pub const DISPLAY_EFFECT: usize = 0x16;
    pub const TRANSFORMATION: usize = 0x17;
    pub const CURRENT_HP: usize = 0x18;
    pub const CURRENT_MP: usize = 0x19;
    pub const MAX_HP: usize = 0x1a;
    pub const MAX_MP: usize = 0x1b;
    pub const SUMMONED: usize = 0x1c;
    pub const FOLLOW_INFO: usize = 0x1d;
    pub const TITLE: usize = 0x1e;
    pub const NAME_NPCSTRINGID: usize = 0x1f;
    pub const TITLE_NPCSTRINGID: usize = 0x20;
    pub const PVP_FLAG: usize = 0x21;
    pub const REPUTATION: usize = 0x22;
    pub const CLAN: usize = 0x23;
    pub const ABNORMALS: usize = 0x24;
    pub const VISUAL_STATE: usize = 0x25;
}

/// HP/MP an NPC packet carried, for the bars.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NpcVitals {
    pub hp: Option<i32>,
    pub max_hp: Option<i32>,
    pub mp: Option<i32>,
    pub max_mp: Option<i32>,
}

/// Reads an L2JMobius Classic `NpcInfo` (0x0c) and folds it into what is known of the NPC.
///
/// Layout: object id, summon-animation byte, mask bit count (37), 5 mask bytes, then the
/// "init" block (its byte size first: attackable, relations, title) and the main block
/// (its u16 size first: everything else, in `NpcInfoType` order). The server sends it
/// whole on spawn and partially later (HP changes, title, abnormals...), so an update for
/// an NPC never seen whole returns `None`: nothing to place it with.
pub fn read_npc_info(body: &[u8], previous: Option<&NpcInfo>) -> Result<Option<(NpcInfo, NpcVitals)>> {
    use npc_block as b;
    let mut r = Reader::new(body);
    if r.read_c()? != OP_NPC_INFO {
        return Err(WireError::Short);
    }
    let object_id = r.read_d()?;
    let spawn_animation = r.read_c()?;
    let bit_count = usize::from(r.read_h()?);
    let mask = r.read_b(bit_count.div_ceil(8))?.to_vec();
    let has = |index: usize| mask_has(&mask, index);
    let mut npc = match previous {
        Some(npc) if npc.object_id == object_id => npc.clone(),
        _ if !has(b::ID) || !has(b::POSITION) => return Ok(None),
        _ => blank_npc(object_id),
    };
    npc.spawn_animation = spawn_animation;
    let init_size = usize::from(r.read_c()?);
    let mut init = Reader::new(r.read_b(init_size)?);
    if has(b::ATTACKABLE) {
        npc.attackable = init.read_c()? != 0;
    }
    if has(b::RELATIONS) {
        init.read_q()?;
    }
    if has(b::TITLE) {
        npc.title = init.read_s()?;
    }
    // Unlike UserInfo's blocks, this size leaves out its own two bytes.
    let block_size = usize::from(r.read_h()?);
    let mut m = Reader::new(r.read_b(block_size)?);
    let mut vitals = NpcVitals::default();
    if has(b::ID) {
        npc.npc_id = m.read_d()?.wrapping_sub(super::packets::NPC_TYPE_OFFSET);
    }
    if has(b::POSITION) {
        npc.x = m.read_d()?;
        npc.y = m.read_d()?;
        npc.z = m.read_d()?;
    }
    if has(b::HEADING) {
        npc.heading = m.read_d()?;
    }
    if has(b::VEHICLE_ID) {
        m.read_d()?;
    }
    if has(b::ATK_CAST_SPEED) {
        npc.p_atk_speed = m.read_d()?;
        npc.m_atk_speed = m.read_d()?;
    }
    if has(b::SPEED_MULTIPLIER) {
        npc.speed_multiplier = f64::from(read_float(&mut m)?);
        npc.attack_speed_multiplier = f64::from(read_float(&mut m)?);
    }
    if has(b::EQUIPPED) {
        npc.rhand = m.read_d()?;
        npc.chest = m.read_d()?;
        npc.lhand = m.read_d()?;
    }
    if has(b::STOP_MODE) {
        // The server writes `!isDead()`: 1 for a living NPC.
        npc.alike_dead = m.read_c()? == 0;
    }
    if has(b::MOVE_MODE) {
        npc.running = m.read_c()? != 0;
    }
    if has(b::SWIM_OR_FLY) {
        m.read_c()?;
    }
    if has(b::TEAM) {
        npc.team = m.read_c()?;
    }
    for index in [b::ENCHANT, b::FLYING, b::CLONE, b::PET_EVOLUTION_ID, b::DISPLAY_EFFECT, b::TRANSFORMATION] {
        if has(index) {
            m.read_d()?;
        }
    }
    if has(b::CURRENT_HP) {
        vitals.hp = Some(m.read_d()?);
    }
    if has(b::CURRENT_MP) {
        vitals.mp = Some(m.read_d()?);
    }
    if has(b::MAX_HP) {
        vitals.max_hp = Some(m.read_d()?);
    }
    if has(b::MAX_MP) {
        vitals.max_mp = Some(m.read_d()?);
    }
    if has(b::SUMMONED) {
        m.read_c()?;
    }
    if has(b::FOLLOW_INFO) {
        m.read_d()?;
        m.read_d()?;
    }
    if has(b::NAME) {
        npc.name = m.read_s()?;
        npc.name_above = !npc.name.is_empty();
    }
    if has(b::NAME_NPCSTRINGID) {
        m.read_d()?;
    }
    if has(b::TITLE_NPCSTRINGID) {
        m.read_d()?;
    }
    if has(b::PVP_FLAG) {
        npc.pvp_flag = i32::from(m.read_c()?);
    }
    if has(b::REPUTATION) {
        npc.karma = m.read_d()?;
    }
    if has(b::CLAN) {
        npc.clan_id = m.read_d()?;
        npc.clan_crest_id = m.read_d()?;
        m.read_d()?;
        npc.ally_id = m.read_d()?;
        npc.ally_crest_id = m.read_d()?;
    }
    Ok(Some((npc, vitals)))
}

fn read_float(r: &mut Reader) -> Result<f32> {
    let bytes = r.read_b(4)?;
    Ok(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Defaults for what the Classic `NpcInfo` no longer carries: speeds and collision come
/// from the client's own npcgrp there. These keep movement and picking sensible.
fn blank_npc(object_id: i32) -> NpcInfo {
    NpcInfo {
        object_id,
        npc_id: 0,
        attackable: false,
        x: 0,
        y: 0,
        z: 0,
        heading: 0,
        m_atk_speed: 333,
        p_atk_speed: 300,
        run_speed: 120,
        walk_speed: 60,
        swim_run_speed: 60,
        swim_walk_speed: 40,
        speed_multiplier: 1.0,
        attack_speed_multiplier: 1.0,
        collision_radius: 10.0,
        collision_height: 22.0,
        rhand: 0,
        chest: 0,
        lhand: 0,
        name_above: false,
        running: true,
        in_combat: false,
        alike_dead: false,
        spawn_animation: 0,
        name: String::new(),
        title: String::new(),
        playable_flag: 0,
        pvp_flag: 0,
        karma: 0,
        abnormal_effect: 0,
        clan_id: 0,
        clan_crest_id: 0,
        ally_id: 0,
        ally_crest_id: 0,
        team: 0,
        base_collision_radius: 10.0,
        base_collision_height: 22.0,
    }
}

/// `StatusUpdate` (0x18): object id, caster id, visible flag, a byte count, then
/// (byte attribute, int value) pairs. High Five had int ids and no caster.
pub fn read_status_update(body: &[u8]) -> Result<super::packets::StatusUpdate> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let object_id = r.read_d()?;
    r.read_d()?; // caster
    r.read_c()?; // visible
    let count = r.read_c()?;
    let mut attributes = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let id = i32::from(r.read_c()?);
        attributes.push((id, r.read_d()?));
    }
    Ok(super::packets::StatusUpdate { object_id, attributes })
}

/// HP/MP carried by an `NpcInfo` as a `StatusUpdate`, for the bars.
pub fn vitals_update(object_id: i32, vitals: NpcVitals) -> Option<super::packets::StatusUpdate> {
    use super::packets::{ATTRIBUTE_CURRENT_HP, ATTRIBUTE_CURRENT_MP, ATTRIBUTE_MAX_HP, ATTRIBUTE_MAX_MP};
    let attributes: Vec<(i32, i32)> = [
        (ATTRIBUTE_MAX_HP, vitals.max_hp),
        (ATTRIBUTE_CURRENT_HP, vitals.hp),
        (ATTRIBUTE_MAX_MP, vitals.max_mp),
        (ATTRIBUTE_CURRENT_MP, vitals.mp),
    ]
    .into_iter()
    .filter_map(|(id, value)| value.map(|v| (id, v)))
    .collect();
    (!attributes.is_empty()).then_some(super::packets::StatusUpdate { object_id, attributes })
}

pub const OP_ITEM_LIST: u8 = 0x11;
pub const OP_INVENTORY_UPDATE: u8 = 0x21;

/// `ItemListType` bits of an item record.
const ITEM_AUGMENT: u16 = 0x01;
const ITEM_ELEMENTAL: u16 = 0x02;
const ITEM_ENCHANT_EFFECT: u16 = 0x04;
const ITEM_VISUAL_ID: u16 = 0x08;
const ITEM_SOUL_CRYSTAL: u16 = 0x10;
const ITEM_PET_EVOLVE: u16 = 0x80;
const ITEM_BLESSED: u16 = 0x100;
const ENCHANT_OPTIONS: usize = 3;

/// One item as `AbstractItemPacket.writeItem` writes it.
fn read_item(r: &mut Reader) -> Result<super::packets::InventoryItem> {
    let mask = r.read_h()?;
    let object_id = r.read_d()?;
    let item_id = r.read_d()?;
    let _location = r.read_c()?;
    let count = r.read_q()?;
    let type2 = i16::from(r.read_c()?);
    let custom_type1 = i16::from(r.read_c()?);
    let equipped = r.read_h()? != 0;
    let body_part = r.read_q()?;
    let enchant = r.read_h()? as i16;
    r.read_d()?; // mana
    r.read_c()?;
    r.read_d()?; // time
    r.read_c()?; // available
    r.read_c()?;
    r.read_c()?;
    if mask & ITEM_AUGMENT != 0 {
        r.read_b(8)?;
    }
    if mask & ITEM_ELEMENTAL != 0 {
        r.read_b(16)?;
    }
    if mask & ITEM_ENCHANT_EFFECT != 0 {
        r.read_b(4 * ENCHANT_OPTIONS)?;
    }
    if mask & ITEM_VISUAL_ID != 0 {
        r.read_d()?;
    }
    if mask & ITEM_SOUL_CRYSTAL != 0 {
        for _ in 0..2 {
            let options = usize::from(r.read_c()?);
            r.read_b(4 * options)?;
        }
    }
    if mask & ITEM_PET_EVOLVE != 0 {
        r.read_b(12)?;
    }
    if mask & ITEM_BLESSED != 0 {
        r.read_c()?;
    }
    Ok(super::packets::InventoryItem {
        type1: 0,
        object_id,
        item_id,
        count: i32::try_from(count).unwrap_or(i32::MAX),
        type2,
        custom_type1,
        equipped,
        body_part: body_part as i32,
        enchant,
        custom_type2: 0,
    })
}

/// `ItemList` (0x11). L2JMobius Classic sends it twice: send type 1 announces the count
/// (no items), send type 2 carries the items. Only the second is a list.
pub fn read_item_list(body: &[u8]) -> Result<Option<super::packets::ItemList>> {
    let mut r = Reader::new(body);
    r.read_c()?;
    if r.read_c()? != 2 {
        return Ok(None);
    }
    let count = r.read_d()?;
    r.read_d()?;
    let count = usize::try_from(count).map_err(|_| WireError::Short)?;
    if count > r.remaining() / 40 + 1 {
        return Err(WireError::Short);
    }
    let items = (0..count).map(|_| read_item(&mut r)).collect::<Result<Vec<_>>>()?;
    Ok(Some(super::packets::ItemList { show_window: false, items }))
}

/// `InventoryUpdate` (0x21): a 0 byte, a 0 int, the count, then (u16 change, item) pairs.
pub fn read_inventory_update(body: &[u8]) -> Result<super::packets::InventoryUpdate> {
    let mut r = Reader::new(body);
    r.read_c()?;
    r.read_c()?;
    r.read_d()?;
    let count = usize::try_from(r.read_d()?).map_err(|_| WireError::Short)?;
    if count > r.remaining() / 40 + 1 {
        return Err(WireError::Short);
    }
    let changes = (0..count)
        .map(|_| {
            let change = r.read_h()?;
            Ok(super::packets::ItemChange { change, item: read_item(&mut r)? })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(super::packets::InventoryUpdate { changes })
}

/// The paperdoll `UserInfo` used to carry, rebuilt from the equipped items: Classic sends
/// equipment through the item list instead. Two-handed weapons sit in the right hand,
/// full armor and all-dress in the chest, the hair slots share the hair index.
pub fn paperdoll_from_items<'a>(items: impl IntoIterator<Item = &'a super::packets::InventoryItem>) -> [PaperdollSlot; PAPERDOLL_SLOTS] {
    use super::packets as p;
    let mut paperdoll = [PaperdollSlot::default(); PAPERDOLL_SLOTS];
    for item in items.into_iter().filter(|item| item.equipped) {
        let part = item.body_part as u32;
        let slots: &[usize] = match part {
            0x0001 => &[p::PAPERDOLL_UNDER],
            0x0002 => &[p::PAPERDOLL_R_EAR],
            0x0004 => &[p::PAPERDOLL_L_EAR],
            0x0006 => &[p::PAPERDOLL_R_EAR, p::PAPERDOLL_L_EAR],
            0x0008 => &[p::PAPERDOLL_NECK],
            0x0010 => &[p::PAPERDOLL_R_FINGER],
            0x0020 => &[p::PAPERDOLL_L_FINGER],
            0x0030 => &[p::PAPERDOLL_R_FINGER, p::PAPERDOLL_L_FINGER],
            0x0040 => &[p::PAPERDOLL_HEAD],
            0x0080 | 0x4000 => &[p::PAPERDOLL_R_HAND],
            0x0100 => &[p::PAPERDOLL_L_HAND],
            0x0200 => &[p::PAPERDOLL_GLOVES],
            0x0400 | 0x8000 | 0x0002_0000 => &[p::PAPERDOLL_CHEST],
            0x0800 => &[p::PAPERDOLL_LEGS],
            0x1000 => &[p::PAPERDOLL_FEET],
            0x2000 => &[p::PAPERDOLL_BACK],
            0x0001_0000 | 0x0004_0000 | 0x0008_0000 => &[p::PAPERDOLL_HAIR],
            _ => &[],
        };
        let worn = PaperdollSlot { object_id: item.object_id, item_id: item.item_id };
        if part == 0x4000 {
            // Two hands (bows, two-handed swords, duals): both hand slots, as the server's
            // CharInfo has it, so the left-hand mesh shows too.
            paperdoll[p::PAPERDOLL_R_HAND] = worn;
            paperdoll[p::PAPERDOLL_LR_HAND] = worn;
        } else if let Some(&slot) = slots.iter().find(|&&slot| paperdoll[slot].item_id == 0).or(slots.first()) {
            paperdoll[slot] = worn;
        }
    }
    paperdoll
}

pub const OP_CHAR_INFO: u8 = 0x31;
/// `CharInfo.PAPERDOLL_ORDER`: under, head, right hand, left hand, gloves, chest, legs,
/// feet, cloak, right hand again (for two-handed), hair, hair 2.
const CHAR_INFO_PAPERDOLL: usize = 12;
/// `ServerPacket.PAPERDOLL_ORDER_AUGMENT` (right hand, left hand, right hand).
const CHAR_INFO_AUGMENTS: usize = 3;
/// `ServerPacket.PAPERDOLL_ORDER_VISUAL_ID`.
const CHAR_INFO_VISUALS: usize = 9;

/// Another player (`CharInfo`, 0x31) as L2JMobius Classic writes it. Only the part the
/// world uses is read; everything after the name color is left alone.
pub fn read_char_info(body: &[u8]) -> Result<super::packets::CharInfo> {
    use super::packets::{EQUIP_HAIR, EQUIP_LRHAND, VISIBLE_EQUIP_SLOTS};
    let mut r = Reader::new(body);
    r.read_c()?;
    r.read_c()?;
    let x = r.read_d()?;
    let y = r.read_d()?;
    let z = r.read_d()?;
    r.read_d()?; // vehicle
    let object_id = r.read_d()?;
    let name = r.read_s()?;
    let race = i32::from(r.read_h()?);
    let sex = i32::from(r.read_c()?);
    let class_id = r.read_d()?;
    let mut paperdoll = [0i32; CHAR_INFO_PAPERDOLL];
    for slot in &mut paperdoll {
        *slot = r.read_d()?;
    }
    r.read_b(8 * CHAR_INFO_AUGMENTS)?;
    let enchant_effect = r.read_c()?;
    r.read_b(4 * CHAR_INFO_VISUALS)?;
    let mut equipped = [0i32; VISIBLE_EQUIP_SLOTS];
    equipped[..EQUIP_LRHAND].copy_from_slice(&paperdoll[..EQUIP_LRHAND]);
    equipped[EQUIP_HAIR] = paperdoll[10];
    let pvp_flag = i32::from(r.read_c()?);
    let karma = r.read_d()?;
    let m_atk_speed = r.read_d()?;
    let p_atk_speed = r.read_d()?;
    let run_speed = i32::from(r.read_h()?);
    let walk_speed = i32::from(r.read_h()?);
    let swim_run_speed = i32::from(r.read_h()?);
    let swim_walk_speed = i32::from(r.read_h()?);
    let fly_run_speed = i32::from(r.read_h()?);
    let fly_walk_speed = i32::from(r.read_h()?);
    r.read_h()?;
    r.read_h()?;
    let speed_multiplier = r.read_f()?;
    let attack_speed_multiplier = r.read_f()?;
    let collision_radius = r.read_f()?;
    let collision_height = r.read_f()?;
    let hair_style = r.read_d()?;
    let hair_color = r.read_d()?;
    let face = r.read_d()?;
    let title = r.read_s()?;
    let clan_id = r.read_d()?;
    let clan_crest_id = r.read_d()?;
    let ally_id = r.read_d()?;
    let ally_crest_id = r.read_d()?;
    let standing = r.read_c()? != 0;
    let running = r.read_c()? != 0;
    let in_combat = r.read_c()? != 0;
    let alike_dead = r.read_c()? != 0;
    let invisible = r.read_c()? != 0;
    let mount_type = r.read_c()?;
    let store_type = r.read_c()?;
    let cubics = (0..r.read_h()?).map(|_| r.read_h()).collect::<Result<Vec<_>>>()?;
    let finding_party = r.read_c()?;
    r.read_c()?; // water or flying
    let recommendations_received = i32::from(r.read_h()?);
    let mount_npc_id = r.read_d()?;
    let active_class_id = r.read_d()?;
    r.read_d()?;
    let enchant = r.read_c()?;
    let team = r.read_c()?;
    let large_crest_id = r.read_d()?;
    let noble = r.read_c()?;
    let hero = r.read_c()?;
    let fishing = r.read_c()?;
    let fish_x = r.read_d()?;
    let fish_y = r.read_d()?;
    let fish_z = r.read_d()?;
    let name_color = r.read_d()?;
    let heading = r.read_d()?;
    Ok(super::packets::CharInfo {
        x,
        y,
        z,
        heading,
        object_id,
        name,
        race,
        sex,
        class_id,
        equipped,
        pvp_flag,
        karma,
        m_atk_speed,
        p_atk_speed,
        run_speed,
        walk_speed,
        swim_run_speed,
        swim_walk_speed,
        ground_run_speed: run_speed,
        ground_walk_speed: walk_speed,
        fly_run_speed,
        fly_walk_speed,
        speed_multiplier,
        attack_speed_multiplier,
        collision_radius,
        collision_height,
        hair_style,
        hair_color,
        face,
        title,
        clan_id,
        clan_crest_id,
        ally_id,
        ally_crest_id,
        sitting: !standing,
        running,
        in_combat,
        alike_dead,
        invisible,
        mount_type,
        store_type,
        cubics,
        finding_party,
        abnormal_effect: 0,
        recommendations_left: 0,
        recommendations_received,
        mount_npc_id,
        active_class_id,
        enchant_effect: enchant.max(enchant_effect),
        team,
        large_crest_id,
        noble,
        hero,
        fishing,
        fish_x,
        fish_y,
        fish_z,
        name_color,
    })
}

pub const OP_CREATURE_SAY: u8 = 0x4a;

/// `CreatureSay` (0x4a): object, chat type, sender name, message id (-1 for free text),
/// the text, then Classic-only trailing bytes (sender level, castle, share id) left unread.
pub fn read_creature_say(body: &[u8]) -> Result<super::packets::Say2> {
    use super::packets::{SAY2_NAME_MAX_CHARS, SAY2_TEXT_MAX_CHARS, Say2, Say2Body};
    let mut r = Reader::new(body);
    r.read_c()?;
    let object_id = r.read_d()?;
    let kind = r.read_d()?;
    let name = r.read_s()?;
    r.read_d()?; // message id
    let text = if r.remaining() >= 2 { r.read_s()? } else { String::new() };
    if name.encode_utf16().count() > SAY2_NAME_MAX_CHARS || text.encode_utf16().count() > SAY2_TEXT_MAX_CHARS {
        return Err(WireError::TooLong);
    }
    Ok(Say2 { object_id, kind, body: Say2Body::Text { name, text } })
}

/// `DeleteObject` (0x08): object id, then a 1 byte "disappear" flag (High Five sends an int).
pub fn read_delete_object(body: &[u8]) -> Result<DeleteObject> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let object_id = r.read_d()?;
    Ok(DeleteObject { object_id })
}

pub const OP_SHORT_CUT_REGISTER: u8 = 0x44;
pub const OP_SHORT_CUT_INIT: u8 = 0x45;

/// One Classic shortcut: d(type) d(slot + page * 12) c(auto use) d(id), then by type: item d(owner)
/// d(reuse group) d d and, in `ShortcutInit`, three more ints; skill h(level) h(sub level) d(reuse
/// group) c d(owner); the rest d(owner).
fn read_classic_shortcut(r: &mut Reader, in_init: bool) -> Result<super::packets::Shortcut> {
    use super::packets::{Shortcut, ShortcutKind};
    let kind = r.read_d()?;
    let slot = r.read_d()?;
    let _auto_use = r.read_c()?;
    let id = r.read_d()?;
    let (kind, character_type) = match kind {
        1 => {
            let owner = r.read_d()?;
            for _ in 0..if in_init { 6 } else { 3 } {
                r.read_d()?;
            }
            (ShortcutKind::Item { object_id: id }, owner)
        }
        2 => {
            let level = i32::from(r.read_h()?);
            let _sub_level = r.read_h()?;
            let _reuse_group = r.read_d()?;
            let _ = r.read_c()?;
            let owner = r.read_d()?;
            (ShortcutKind::Skill { skill_id: id, level }, owner)
        }
        3 => (ShortcutKind::Action { id }, r.read_d()?),
        4 => (ShortcutKind::Macro { id }, r.read_d()?),
        5 => (ShortcutKind::Recipe { id }, r.read_d()?),
        other => (ShortcutKind::Other { kind: other }, r.read_d()?),
    };
    Ok(Shortcut { slot, kind, character_type })
}

pub fn read_short_cut_init(body: &[u8]) -> Result<super::packets::ShortCutInit> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let declared = r.read_d()?;
    if declared < 0 || declared as usize > r.remaining() / 17 {
        return Err(WireError::TooLong);
    }
    let mut shortcuts = Vec::with_capacity(declared as usize);
    for _ in 0..declared {
        shortcuts.push(read_classic_shortcut(&mut r, true)?);
    }
    Ok(super::packets::ShortCutInit { shortcuts })
}

pub fn read_short_cut_register(body: &[u8]) -> Result<super::packets::Shortcut> {
    let mut r = Reader::new(body);
    r.read_c()?;
    read_classic_shortcut(&mut r, false)
}

pub const OP_ABNORMAL_STATUS_UPDATE: u8 = 0x85;

/// `AbnormalStatusUpdate` of L2JMobius Classic: h(count), then per effect d(skill) h(level)
/// d(abnormal type) and the seconds left as an optional int (h, or h(32767) then d; -1 for
/// auras and toggles).
pub fn read_abnormal_status_update(body: &[u8]) -> Result<super::packets::MagicEffectIcons> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let count = r.read_h()?;
    let mut effects = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let skill_id = r.read_d()?;
        let level = r.read_h()?;
        let _abnormal_type = r.read_d()?;
        let short = r.read_h()? as i16;
        let duration = if short == i16::MAX { r.read_d()? } else { i32::from(short) };
        effects.push(super::packets::Buff { skill_id, level, duration });
    }
    Ok(super::packets::MagicEffectIcons { effects })
}

pub const OP_SKILL_LIST: u8 = 0x5f;
pub const OP_MY_TARGET_SELECTED: u8 = 0xb9;

/// `SkillList` of L2JMobius Classic: count, then per skill d(passive) h(level) h(sub level) d(id)
/// d(reuse group) c(disabled) c(enchanted); a trailing d(last learned skill).
pub fn read_skill_list(body: &[u8]) -> Result<super::packets::SkillList> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let declared = r.read_d()?;
    if declared < 0 || declared as usize > r.remaining() / 18 {
        return Err(WireError::TooLong);
    }
    let mut skills = Vec::with_capacity(declared as usize);
    for _ in 0..declared {
        let passive = r.read_d()? != 0;
        let level = i32::from(r.read_h()?);
        let _sub_level = r.read_h()?;
        let id = r.read_d()?;
        let _reuse_group = r.read_d()?;
        let _disabled = r.read_c()?;
        let _enchanted = r.read_c()?;
        skills.push(super::packets::SkillEntry { passive, level, id });
    }
    Ok(super::packets::SkillList { skills })
}

/// `MyTargetSelected` of L2JMobius Classic: d(1) d(object) h(color) d(0).
pub fn read_my_target_selected(body: &[u8]) -> Result<super::packets::MyTargetSelected> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let _one = r.read_d()?;
    let object_id = r.read_d()?;
    let color = r.read_h()? as i16;
    Ok(super::packets::MyTargetSelected { object_id, color })
}

/// `WriteBuffer.writeSizedString`: a 16 bit character count, then UTF-16LE, no terminator.
fn read_sized_string(r: &mut Reader) -> Result<String> {
    let chars = usize::from(r.read_h()?);
    let bytes = r.read_b(chars * 2)?;
    let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Ok(String::from_utf16_lossy(&units))
}

fn blank_head(object_id: i32) -> UserInfoHead {
    UserInfoHead {
        abnormal_effect: 0,
        x: 0,
        y: 0,
        z: 0,
        heading: 0,
        object_id,
        name: String::new(),
        race: 0,
        sex: 0,
        class_id: 0,
        level: 1,
        exp: 0,
        max_hp: 1,
        hp: 1,
        max_mp: 1,
        mp: 1,
        pvp_flag: 0,
        karma: 0,
        run_speed: 120,
        walk_speed: 80,
        swim_run_speed: 50,
        swim_walk_speed: 50,
        speed_multiplier: 1.0,
        attack_speed_multiplier: 1.0,
        collision_radius: 9.0,
        collision_height: 23.0,
        hair_style: 0,
        hair_color: 0,
        face: 0,
        builder_level: 0,
        title: String::new(),
        max_cp: 0,
        cp: 0,
        stats: UserStats::default(),
        paperdoll: [PaperdollSlot::default(); PAPERDOLL_SLOTS],
        inventory_limit: 80,
        name_color: 0x00ff_ffff,
        social: UserSocial::default(),
        enchant_effect: 0,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn classic_abnormal_status() {
        let mut b = vec![OP_ABNORMAL_STATUS_UPDATE];
        b.extend(3u16.to_le_bytes());
        for (id, level, time) in [(1040i32, 3u16, 1180i32), (1068, 2, 40000), (312, 1, -1)] {
            b.extend(id.to_le_bytes());
            b.extend(level.to_le_bytes());
            b.extend(0i32.to_le_bytes());
            if time >= 32767 {
                b.extend(32767u16.to_le_bytes());
                b.extend(time.to_le_bytes());
            } else {
                b.extend((time as i16).to_le_bytes());
            }
        }
        let icons = read_abnormal_status_update(&b).unwrap();
        let got: Vec<_> = icons.effects.iter().map(|e| (e.skill_id, e.level, e.duration)).collect();
        assert_eq!(got, vec![(1040, 3, 1180), (1068, 2, 40000), (312, 1, -1)]);
    }

    #[test]
    fn classic_shortcuts_of_every_kind() {
        use crate::game::packets::ShortcutKind;
        let mut b = vec![OP_SHORT_CUT_INIT];
        b.extend(3i32.to_le_bytes());
        // a skill on page 1, slot 2
        b.extend(2i32.to_le_bytes());
        b.extend(14i32.to_le_bytes());
        b.push(0);
        b.extend(1177i32.to_le_bytes());
        b.extend(5u16.to_le_bytes());
        b.extend(0u16.to_le_bytes());
        b.extend(0i32.to_le_bytes());
        b.push(0);
        b.extend(1i32.to_le_bytes());
        // an item
        b.extend(1i32.to_le_bytes());
        b.extend(0i32.to_le_bytes());
        b.push(0);
        b.extend(0x1000_0001i32.to_le_bytes());
        for value in [1i32, 0, 0, 0, 0, 0, 0] {
            b.extend(value.to_le_bytes());
        }
        // an action
        b.extend(3i32.to_le_bytes());
        b.extend(1i32.to_le_bytes());
        b.push(0);
        b.extend(2i32.to_le_bytes());
        b.extend(1i32.to_le_bytes());
        let init = read_short_cut_init(&b).unwrap();
        assert_eq!(init.shortcuts.len(), 3);
        assert_eq!(init.shortcuts[0].kind, ShortcutKind::Skill { skill_id: 1177, level: 5 });
        assert_eq!((init.shortcuts[0].page(), init.shortcuts[0].slot_in_page()), (1, 2));
        assert_eq!(init.shortcuts[1].kind, ShortcutKind::Item { object_id: 0x1000_0001 });
        assert_eq!(init.shortcuts[2].kind, ShortcutKind::Action { id: 2 });
    }

    #[test]
    fn npc_info_as_the_server_sent_it() {
        // The first 45 bytes are a real Giran NPC from the phone's log; the rest follows its mask.
        let mut body: Vec<u8> = vec![
            0x0c, 0x7e, 0x39, 0x00, 0x10, 0x00, 0x25, 0x00, 0xed, 0xbc, 0x1c, 0xf0, 0x04, 0x09, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x3b, 0x00, 0xc0, 0xb7, 0x0f, 0x00, 0xc4, 0x45, 0x01, 0x00, 0xc0, 0x41, 0x02, 0x00, 0xb8,
            0xf2, 0xff, 0xff, 0x00, 0x40, 0x00, 0x00,
        ];
        for value in [253i32, 333] {
            body.extend(value.to_le_bytes());
        }
        body.extend(1.0f32.to_le_bytes());
        body.extend(1.0f32.to_le_bytes());
        body.extend([1u8, 1u8]);
        body.extend(0i32.to_le_bytes());
        for value in [2444i32, 1192, 2444, 1192] {
            body.extend(value.to_le_bytes());
        }
        body.push(0);
        assert_eq!(body.len(), 84);
        let (npc, vitals) = read_npc_info(&body, None).unwrap().unwrap();
        assert_eq!((npc.object_id, npc.npc_id, npc.x, npc.y, npc.z), (0x1000_397e, 30080, 83396, 147904, -3400));
        assert!(npc.running);
        assert!(!npc.alike_dead);
        assert_eq!((vitals.hp, vitals.max_hp), (Some(2444), Some(2444)));
    }

    #[test]
    fn classic_skill_list_and_target() {
        let mut b = vec![OP_SKILL_LIST];
        b.extend(2i32.to_le_bytes());
        for (passive, level, id) in [(0i32, 3u16, 1177i32), (1, 1, 141)] {
            b.extend(passive.to_le_bytes());
            b.extend(level.to_le_bytes());
            b.extend(0u16.to_le_bytes());
            b.extend(id.to_le_bytes());
            b.extend(0i32.to_le_bytes());
            b.extend([0u8, 0u8]);
        }
        b.extend(0i32.to_le_bytes());
        let list = read_skill_list(&b).unwrap();
        assert_eq!(list.skills.len(), 2);
        assert_eq!((list.skills[0].id, list.skills[0].level, list.skills[0].passive), (1177, 3, false));
        assert!(list.skills[1].passive);
        let mut t = vec![OP_MY_TARGET_SELECTED];
        t.extend(1i32.to_le_bytes());
        t.extend(0x1000_0042i32.to_le_bytes());
        t.extend(5u16.to_le_bytes());
        t.extend(0i32.to_le_bytes());
        let target = read_my_target_selected(&t).unwrap();
        assert_eq!((target.object_id, target.color), (0x1000_0042, 5));
    }

    use super::*;
    use crate::wire::Writer;

    fn sized(w: &mut Writer, text: &str) {
        w.write_h(text.encode_utf16().count() as u16);
        for unit in text.encode_utf16() {
            w.write_h(unit);
        }
    }

    /// Builds a `UserInfo` the way `writeImpl` does: header, mask, then each chosen block.
    fn user_info(object_id: i32, blocks: &[usize], name: &str) -> Vec<u8> {
        let mut mask = [0u8; 4];
        for &b in blocks {
            mask[b >> 3] |= 0x80 >> (b & 7);
        }
        let mut w = Writer::new();
        w.write_c(OP_USER_INFO);
        w.write_d(object_id);
        w.write_d(0);
        w.write_h(28);
        w.write_b(&mask);
        for index in 0..block::COUNT {
            if !blocks.contains(&index) {
                continue;
            }
            match index {
                block::RELATION => w.write_d(7),
                block::BASIC_INFO => {
                    w.write_h(23 + 2 * name.encode_utf16().count() as u16);
                    sized(&mut w, name);
                    w.write_c(0);
                    w.write_c(4); // dwarf
                    w.write_c(0);
                    w.write_d(53);
                    w.write_d(57);
                    w.write_d(81);
                    w.write_d(57);
                }
                block::BASE_STATS => {
                    w.write_h(18);
                    for v in [39, 29, 45, 20, 10, 27, 0, 0] {
                        w.write_h(v);
                    }
                }
                block::MAX_HPCPMP => {
                    w.write_h(14);
                    w.write_d(5503);
                    w.write_d(3715);
                    w.write_d(1656);
                }
                block::CURRENT_HPMPCP_EXP_SP => {
                    w.write_h(38);
                    w.write_d(3396);
                    w.write_d(2701);
                    w.write_d(1656);
                    w.write_q(9_000_000_000);
                    w.write_q(1_234_567_890_123);
                    w.write_f(0.5);
                }
                block::ENCHANT_LEVEL => {
                    w.write_h(4);
                    w.write_c(16);
                    w.write_c(0);
                }
                block::APPEARANCE => {
                    w.write_h(15);
                    w.write_d(1);
                    w.write_d(2);
                    w.write_d(0);
                    w.write_c(1);
                }
                block::STATUS => {
                    w.write_h(6);
                    w.write_c(0);
                    w.write_c(0);
                    w.write_c(0);
                    w.write_c(0);
                }
                block::STATS => {
                    w.write_h(64);
                    w.write_h(20);
                    for v in [1000, 400, 800, 90, 100, 120, 600, 333, 400, 50, 700, 30, 40, 0, 0] {
                        w.write_d(v);
                    }
                }
                block::POSITION => {
                    w.write_h(18);
                    w.write_d(-71_338);
                    w.write_d(258_271);
                    w.write_d(-3_104);
                    w.write_d(0);
                }
                block::SPEED => {
                    w.write_h(18);
                    for v in [140, 90, 60, 60, 0, 0, 140, 90] {
                        w.write_h(v);
                    }
                }
                block::MULTIPLIER => {
                    w.write_h(18);
                    w.write_f(1.1);
                    w.write_f(1.2);
                }
                block::COL_RADIUS_HEIGHT => {
                    w.write_h(18);
                    w.write_f(9.0);
                    w.write_f(18.0);
                }
                block::CLAN => {
                    let title = "L2 EQUINOX";
                    w.write_h(2 + 2 + 2 * title.len() as u16 + 2 + 4 * 4 + 1 + 4 * 2 + 1);
                    sized(&mut w, title);
                    w.write_h(0);
                    w.write_d(5);
                    w.write_d(0);
                    w.write_d(6);
                    w.write_d(0);
                    w.write_c(0);
                    w.write_d(0);
                    w.write_d(0);
                    w.write_c(0);
                }
                block::SOCIAL => {
                    w.write_h(30);
                    w.write_c(1);
                    w.write_d(-10);
                    w.write_c(0);
                    w.write_c(0);
                    w.write_c(0);
                    w.write_d(23);
                    w.write_d(184);
                    w.write_h(0);
                    w.write_h(0);
                    w.write_d(0);
                    w.write_d(0);
                }
                block::VITA_FAME => {
                    w.write_h(19);
                    w.write_d(140_000);
                    w.write_c(0);
                    w.write_d(0);
                    w.write_d(0);
                    w.write_c(0);
                    w.write_h(0);
                    w.write_c(0);
                }
                block::MOVEMENTS => {
                    w.write_h(4);
                    w.write_c(0);
                    w.write_c(1);
                }
                block::COLOR => {
                    w.write_h(10);
                    w.write_d(0xffffff);
                    w.write_d(0xffff77);
                }
                block::INVENTORY_LIMIT => {
                    w.write_h(13);
                    w.write_h(0);
                    w.write_h(0);
                    w.write_h(120);
                    w.write_b(&[0; 5]);
                }
                block::ELIXIR_USED => {
                    w.write_d(0);
                    w.write_h(0);
                }
                _ => {
                    // Blocks this reader skips: an opaque body of the advertised size.
                    w.write_h(6);
                    w.write_d(0x1234_5678);
                }
            }
        }
        w.into_bytes()
    }

    fn npc_info(object_id: i32, blocks: &[usize], title: &str, name: &str) -> Vec<u8> {
        use npc_block as b;
        let mut mask = [0u8; 5];
        for &i in blocks {
            mask[i >> 3] |= 0x80 >> (i & 7);
        }
        let mut init = Writer::new();
        if blocks.contains(&b::ATTACKABLE) {
            init.write_c(1);
        }
        if blocks.contains(&b::RELATIONS) {
            init.write_q(0);
        }
        if blocks.contains(&b::TITLE) {
            init.write_s(title);
        }
        let init = init.into_bytes();
        let mut main = Writer::new();
        if blocks.contains(&b::ID) {
            main.write_d(1_020_001);
        }
        if blocks.contains(&b::POSITION) {
            main.write_d(100);
            main.write_d(200);
            main.write_d(-300);
        }
        if blocks.contains(&b::HEADING) {
            main.write_d(9000);
        }
        if blocks.contains(&b::ATK_CAST_SPEED) {
            main.write_d(253);
            main.write_d(333);
        }
        if blocks.contains(&b::SPEED_MULTIPLIER) {
            main.write_b(&1.5f32.to_le_bytes());
            main.write_b(&1.0f32.to_le_bytes());
        }
        if blocks.contains(&b::MOVE_MODE) {
            main.write_c(0);
        }
        if blocks.contains(&b::CURRENT_HP) {
            main.write_d(40);
        }
        if blocks.contains(&b::MAX_HP) {
            main.write_d(80);
        }
        if blocks.contains(&b::NAME) {
            main.write_s(name);
        }
        if blocks.contains(&b::NAME_NPCSTRINGID) {
            main.write_d(-1);
        }
        if blocks.contains(&b::VISUAL_STATE) {
            main.write_c(0);
        }
        let main = main.into_bytes();
        let mut w = Writer::new();
        w.write_c(OP_NPC_INFO);
        w.write_d(object_id);
        w.write_c(0);
        w.write_h(37);
        w.write_b(&mask);
        w.write_c(init.len() as u8);
        w.write_b(&init);
        w.write_h(main.len() as u16);
        w.write_b(&main);
        w.into_bytes()
    }

    #[test]
    fn npc_spawn_then_hp_update() {
        use npc_block as b;
        let spawn = [b::ID, b::ATTACKABLE, b::TITLE, b::POSITION, b::HEADING, b::ATK_CAST_SPEED, b::SPEED_MULTIPLIER, b::MOVE_MODE, b::CURRENT_HP, b::MAX_HP, b::NAME, b::NAME_NPCSTRINGID, b::VISUAL_STATE];
        let (npc, vitals) = read_npc_info(&npc_info(7, &spawn, "Mestre", "Gremlin"), None).unwrap().unwrap();
        assert_eq!((npc.object_id, npc.npc_id), (7, 20001));
        assert!(npc.attackable);
        assert_eq!(npc.title, "Mestre");
        assert_eq!(npc.name, "Gremlin");
        assert_eq!((npc.x, npc.y, npc.z, npc.heading), (100, 200, -300, 9000));
        assert_eq!(npc.speed_multiplier, 1.5);
        assert!(!npc.running);
        assert_eq!((vitals.hp, vitals.max_hp), (Some(40), Some(80)));
        let (again, vitals) = read_npc_info(&npc_info(7, &[b::CURRENT_HP], "", ""), Some(&npc)).unwrap().unwrap();
        assert_eq!(vitals.hp, Some(40));
        assert_eq!((again.x, again.name.as_str()), (100, "Gremlin"));
        assert!(read_npc_info(&npc_info(8, &[b::CURRENT_HP], "", ""), None).unwrap().is_none());
    }

    fn item(w: &mut Writer, mask: u16, object_id: i32, item_id: i32, count: i64, equipped: bool) {
        w.write_h(mask);
        w.write_d(object_id);
        w.write_d(item_id);
        w.write_c(if equipped { 255 } else { 0 });
        w.write_q(count);
        w.write_c(0);
        w.write_c(0);
        w.write_h(u16::from(equipped));
        w.write_q(0x0400);
        w.write_h(7);
        w.write_d(-1);
        w.write_c(0);
        w.write_d(-9999);
        w.write_c(1);
        w.write_c(0);
        w.write_c(0);
        if mask & ITEM_AUGMENT != 0 {
            w.write_d(1);
            w.write_d(2);
        }
        if mask & ITEM_ELEMENTAL != 0 {
            w.write_b(&[0; 16]);
        }
        if mask & ITEM_VISUAL_ID != 0 {
            w.write_d(5);
        }
        if mask & ITEM_SOUL_CRYSTAL != 0 {
            w.write_c(1);
            w.write_d(3);
            w.write_c(0);
        }
        if mask & ITEM_BLESSED != 0 {
            w.write_c(1);
        }
    }

    #[test]
    fn item_list_and_inventory_update() {
        let mut w = Writer::new();
        w.write_c(OP_ITEM_LIST);
        w.write_c(1);
        w.write_d(0);
        w.write_d(2);
        w.write_b(&[0, 0]);
        assert_eq!(read_item_list(&w.into_bytes()).unwrap(), None);
        let mut w = Writer::new();
        w.write_c(OP_ITEM_LIST);
        w.write_c(2);
        w.write_d(2);
        w.write_d(2);
        item(&mut w, 0, 10, 57, 5_000_000_000, false);
        item(&mut w, ITEM_AUGMENT | ITEM_ELEMENTAL | ITEM_VISUAL_ID | ITEM_SOUL_CRYSTAL | ITEM_BLESSED, 11, 2497, 1, true);
        let list = read_item_list(&w.into_bytes()).unwrap().unwrap();
        assert_eq!(list.items.len(), 2);
        assert_eq!((list.items[0].item_id, list.items[0].count), (57, i32::MAX));
        assert!(list.items[1].equipped);
        assert_eq!((list.items[1].object_id, list.items[1].enchant, list.items[1].body_part), (11, 7, 0x0400));
        let mut w = Writer::new();
        w.write_c(OP_INVENTORY_UPDATE);
        w.write_c(0);
        w.write_d(0);
        w.write_d(1);
        w.write_h(2);
        item(&mut w, 0, 10, 57, 100, false);
        let update = read_inventory_update(&w.into_bytes()).unwrap();
        assert_eq!(update.changes[0].change, 2);
        assert_eq!(update.changes[0].item.count, 100);
    }

    #[test]
    fn paperdoll_comes_from_equipped_items() {
        use super::super::packets::{InventoryItem, PAPERDOLL_CHEST, PAPERDOLL_L_FINGER, PAPERDOLL_R_FINGER, PAPERDOLL_R_HAND};
        let item = |object_id, item_id, body_part, equipped| InventoryItem { type1: 0, object_id, item_id, count: 1, type2: 0, custom_type1: 0, equipped, body_part, enchant: 0, custom_type2: 0 };
        let items = [item(1, 2, 0x4000, true), item(2, 1146, 0x0400, true), item(3, 875, 0x0030, true), item(4, 876, 0x0030, true), item(5, 57, 0, false)];
        let doll = paperdoll_from_items(&items);
        assert_eq!(doll[PAPERDOLL_R_HAND].item_id, 2);
        assert_eq!(doll[PAPERDOLL_CHEST].object_id, 2);
        assert_eq!((doll[PAPERDOLL_R_FINGER].item_id, doll[PAPERDOLL_L_FINGER].item_id), (875, 876));
    }

    #[test]
    fn reads_another_player() {
        let mut w = Writer::new();
        w.write_c(OP_CHAR_INFO);
        w.write_c(0);
        for v in [1, 2, 3, 0, 77] {
            w.write_d(v);
        }
        w.write_s("Gait");
        w.write_h(4);
        w.write_c(1);
        w.write_d(53);
        for slot in 0..CHAR_INFO_PAPERDOLL as i32 {
            w.write_d(100 + slot);
        }
        w.write_b(&[0; 8 * CHAR_INFO_AUGMENTS]);
        w.write_c(3);
        w.write_b(&[0; 4 * CHAR_INFO_VISUALS]);
        w.write_c(1);
        w.write_d(-5);
        w.write_d(333);
        w.write_d(400);
        for v in [140, 90, 60, 60, 0, 0, 0, 0] {
            w.write_h(v);
        }
        for v in [1.1, 1.2, 9.0, 18.0] {
            w.write_f(v);
        }
        for v in [1, 2, 0] {
            w.write_d(v);
        }
        w.write_s("titulo");
        for v in [5, 6, 0, 0] {
            w.write_d(v);
        }
        for v in [1, 1, 0, 0, 0, 0, 0] {
            w.write_c(v);
        }
        w.write_h(1);
        w.write_h(9);
        w.write_c(0);
        w.write_c(0);
        w.write_h(3);
        w.write_d(0);
        w.write_d(57);
        w.write_d(0);
        w.write_c(16);
        w.write_c(0);
        w.write_d(0);
        w.write_c(1);
        w.write_c(0);
        w.write_c(0);
        for v in [0, 0, 0, 0xffffff, 32768] {
            w.write_d(v);
        }
        w.write_b(&[0; 40]); // the rest, not read
        let info = read_char_info(&w.into_bytes()).unwrap();
        assert_eq!((info.object_id, info.name.as_str(), info.race, info.sex, info.class_id), (77, "Gait", 4, 1, 53));
        assert_eq!((info.x, info.y, info.z, info.heading), (1, 2, 3, 32768));
        assert_eq!(info.equipped[2], 102);
        assert_eq!(info.equipped[super::super::packets::EQUIP_LRHAND], 0);
        assert_eq!(info.equipped[super::super::packets::EQUIP_HAIR], 110);
        assert_eq!((info.run_speed, info.speed_multiplier, info.collision_height), (140, 1.1, 18.0));
        assert_eq!((info.title.as_str(), info.clan_id), ("titulo", 5));
        assert!(!info.sitting && info.running);
        assert_eq!(info.cubics, [9]);
        assert_eq!((info.active_class_id, info.enchant_effect, info.noble), (57, 16, 1));
        assert_eq!(info.name_color, 0xffffff);
    }

    #[test]
    fn chat_line_ignores_the_classic_tail() {
        let mut w = Writer::new();
        w.write_c(OP_CREATURE_SAY);
        w.write_d(5);
        w.write_d(1);
        w.write_s("VAGABUNDO");
        w.write_d(-1);
        w.write_s("tão on ??");
        w.write_b(&[0x10, 80, 0, 0, 0]);
        let say = read_creature_say(&w.into_bytes()).unwrap();
        assert_eq!(say, super::super::packets::Say2::text(5, 1, "VAGABUNDO", "tão on ??"));
    }

    #[test]
    fn mask_bits_run_from_the_high_bit() {
        assert!(mask_has(&[0x80, 0, 0, 0], block::RELATION));
        assert!(mask_has(&[0x40, 0, 0, 0], block::BASIC_INFO));
        assert!(mask_has(&[0, 0x20, 0, 0], block::POSITION));
        assert!(mask_has(&[0, 0, 0, 0x10], block::ELIXIR_USED));
        assert!(!mask_has(&[0xff], 9));
    }

    #[test]
    fn full_user_info_after_enter_world() {
        let all: Vec<usize> = (0..block::COUNT).collect();
        let user = read_user_info(&user_info(268_480_000, &all, "Inacio"), None).unwrap();
        assert!(user.is_complete());
        let head = &user.head;
        assert_eq!(head.object_id, 268_480_000);
        assert_eq!(head.name, "Inacio");
        assert_eq!((head.race, head.class_id, head.level), (4, 57, 81));
        assert_eq!(user.base_class_id, 53);
        assert_eq!((head.max_hp, head.max_mp, head.max_cp), (5503, 3715, 1656));
        assert_eq!((head.hp, head.mp, head.cp), (3396, 2701, 1656));
        assert_eq!(user.exp, 1_234_567_890_123);
        assert_eq!(head.exp, i32::MAX);
        assert_eq!(user.exp_percent, 0.5);
        assert_eq!((head.x, head.y, head.z), (-71_338, 258_271, -3_104));
        assert_eq!((head.run_speed, head.walk_speed), (140, 90));
        assert_eq!(head.speed_multiplier, 1.1);
        assert_eq!(head.collision_height, 18.0);
        assert_eq!(head.title, "L2 EQUINOX");
        assert_eq!(head.social.clan_id, 5);
        assert_eq!(head.social.pk_kills, 23);
        assert_eq!(user.pvp_kills, 184);
        assert_eq!(head.karma, -10);
        assert_eq!(user.vitality, 140_000);
        assert_eq!(head.inventory_limit, 120);
        assert_eq!(head.stats.p_atk, 1000);
        assert_eq!(head.stats.m_def, 700);
        assert_eq!(head.stats.str_, 39);
        assert_eq!(head.enchant_effect, 16);
        assert_eq!(user.relation, 7);
    }

    #[test]
    fn partial_update_keeps_what_it_does_not_carry() {
        let all: Vec<usize> = (0..block::COUNT).collect();
        let first = read_user_info(&user_info(1, &all, "Inacio"), None).unwrap();
        let mut update = user_info(1, &[block::CURRENT_HPMPCP_EXP_SP], "");
        // Only HP changes: patch the first int of the block.
        let hp_at = 1 + 4 + 4 + 2 + 4 + 2;
        update[hp_at..hp_at + 4].copy_from_slice(&100i32.to_le_bytes());
        let second = read_user_info(&update, Some(&first)).unwrap();
        assert_eq!(second.head.hp, 100);
        assert_eq!(second.head.name, "Inacio");
        assert_eq!((second.head.x, second.head.level), (first.head.x, 81));
        let partial_only = read_user_info(&update, None).unwrap();
        assert!(!partial_only.is_complete());
    }

    #[test]
    fn another_object_starts_fresh_and_truncation_is_an_error() {
        let all: Vec<usize> = (0..block::COUNT).collect();
        let first = read_user_info(&user_info(1, &all, "A"), None).unwrap();
        let other = read_user_info(&user_info(2, &[block::POSITION], ""), Some(&first)).unwrap();
        assert_eq!(other.head.name, "");
        let full = user_info(1, &all, "A");
        for end in [5, 15, 40, full.len() - 7] {
            assert!(read_user_info(&full[..end], None).is_err(), "cortado em {end}");
        }
    }
}

pub const OP_EX: u8 = 0xfe;
pub const EX_NPC_QUEST_HTML_MESSAGE: u16 = 0x8e;

/// `ExNpcQuestHtmlMessage` (FE 8E): a quest script's dialog — the NPC, the page and the quest.
/// It shows like an NPC dialog; the quest id stands where `NpcHtmlMessage` has the item.
pub fn read_npc_quest_html_message(body: &[u8]) -> Result<super::packets::NpcHtmlMessage> {
    let mut r = Reader::new(body);
    r.read_c()?;
    r.read_h()?;
    let npc_object_id = r.read_d()?;
    let html = r.read_s()?;
    let _quest_id = r.read_d().unwrap_or(0);
    Ok(super::packets::NpcHtmlMessage { npc_object_id, html, item_id: 0 })
}

/// The sub-opcode of an `FE` packet.
pub fn ex_opcode(body: &[u8]) -> Option<u16> {
    (body.len() >= 3 && body[0] == OP_EX).then(|| u16::from_le_bytes([body[1], body[2]]))
}

#[cfg(test)]
mod quest_html_tests {
    use super::*;

    #[test]
    fn quest_dialog_reads_like_an_npc_dialog() {
        let mut body = vec![0xfe, 0x8e, 0x00];
        body.extend(0x1234_5678i32.to_le_bytes());
        for unit in "<html>oi</html>".encode_utf16().chain([0]) {
            body.extend(unit.to_le_bytes());
        }
        body.extend(255i32.to_le_bytes());
        assert_eq!(ex_opcode(&body), Some(EX_NPC_QUEST_HTML_MESSAGE));
        let html = read_npc_quest_html_message(&body).unwrap();
        assert_eq!((html.npc_object_id, html.html.as_str()), (0x1234_5678, "<html>oi</html>"));
    }
}

pub const OP_QUEST_LIST: u8 = 0x86;

/// `QuestList` of Classic: h count, then per quest d id and d condition bits; a fixed
/// one-time-quest mask follows, which the client does not need.
pub fn read_quest_list(body: &[u8]) -> Result<super::packets::QuestList> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let declared = usize::from(r.read_h()?);
    if declared > r.remaining() / 8 {
        return Err(WireError::TooLong);
    }
    let mut quests = Vec::with_capacity(declared);
    for _ in 0..declared {
        let quest_id = r.read_d()?;
        let cond = r.read_d()?;
        quests.push(super::packets::QuestState { quest_id, cond });
    }
    Ok(super::packets::QuestList { quests, extras: Vec::new() })
}

#[cfg(test)]
mod quest_list_tests {
    #[test]
    fn quest_list_ignores_the_mask() {
        let mut body = vec![0x86, 1, 0];
        body.extend(255i32.to_le_bytes());
        body.extend(3i32.to_le_bytes());
        body.extend([0u8; 128]);
        let list = super::read_quest_list(&body).unwrap();
        assert_eq!((list.quests.len(), list.quests[0].quest_id, list.quests[0].cond), (1, 255, 3));
    }
}

pub const OP_ACQUIRE_SKILL_LIST: u8 = 0x90;

/// `AcquireSkillList` of Classic, which the server pushes for the skill window's "learn" tab:
/// h count, then per skill d id, h level, q SP, c player level needed, c 0, c known, the
/// items it takes (c count, then d id and q count each) and the skills it replaces (c count,
/// then d id and h level each).
pub fn read_acquire_skill_list(body: &[u8]) -> Result<super::packets::AcquireSkillList> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let declared = usize::from(r.read_h()?);
    if declared > r.remaining() / 18 {
        return Err(WireError::TooLong);
    }
    let mut skills = Vec::with_capacity(declared);
    for _ in 0..declared {
        let id = r.read_d()?;
        let level = i32::from(r.read_h()?);
        let sp = r.read_q()?;
        let needs_level = i32::from(r.read_c()?);
        r.read_c()?;
        let _known = r.read_c()?;
        for _ in 0..r.read_c()? {
            r.read_d()?;
            r.read_q()?;
        }
        for _ in 0..r.read_c()? {
            r.read_d()?;
            r.read_h()?;
        }
        skills.push(super::packets::LearnableSkill { id, next_level: level, max_level: level, sp_cost: sp.clamp(0, i64::from(i32::MAX)) as i32, requirements: needs_level });
    }
    Ok(super::packets::AcquireSkillList { mode: 0, skills })
}

/// `RequestAcquireSkill` of Classic: d id, h level, h sub-level, d type (0 for the class).
pub fn request_acquire_skill(skill_id: i32, level: i32, kind: i32) -> Vec<u8> {
    let mut w = crate::wire::Writer::new();
    w.write_c(0x7c);
    w.write_d(skill_id);
    w.write_h(level as u16);
    w.write_h(0);
    w.write_d(kind);
    w.into_bytes()
}

#[cfg(test)]
mod acquire_tests {
    use super::*;

    #[test]
    fn learnable_skills_read_with_items_and_replacements() {
        let mut body = vec![0x90, 2, 0];
        body.extend(3i32.to_le_bytes());
        body.extend(2u16.to_le_bytes());
        body.extend(150i64.to_le_bytes());
        body.extend([5, 0, 0, 1]);
        body.extend(1458i32.to_le_bytes());
        body.extend(1i64.to_le_bytes());
        body.push(0);
        body.extend(1177i32.to_le_bytes());
        body.extend(1u16.to_le_bytes());
        body.extend(0i64.to_le_bytes());
        body.extend([1, 0, 0, 0, 1]);
        body.extend(1176i32.to_le_bytes());
        body.extend(1u16.to_le_bytes());
        let list = read_acquire_skill_list(&body).unwrap();
        assert_eq!(list.skills.len(), 2);
        assert_eq!((list.skills[0].id, list.skills[0].next_level, list.skills[0].sp_cost, list.skills[0].requirements), (3, 2, 150, 5));
        assert_eq!(list.skills[1].id, 1177);
        assert_eq!(request_acquire_skill(3, 2, 0), [0x7c, 3, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]);
    }
}

pub const OP_MULTI_SELL_LIST: u8 = 0xd0;

/// The augment (2 d), attributes (8 h) and soul crystal options (c count + d each, twice)
/// every item of a Classic multisell carries.
fn skip_item_extras(r: &mut Reader) -> Result<()> {
    r.read_d()?;
    r.read_d()?;
    for _ in 0..8 {
        r.read_h()?;
    }
    for _ in 0..2 {
        for _ in 0..r.read_c()? {
            r.read_d()?;
        }
    }
    Ok(())
}

/// `MultiSellList` of Classic, one page of 40 offers: c 0, d list, c type, d page, d finished,
/// d page size, d offers here, c 0, c chance list, d 32; per offer d id, c stackable, h
/// enchant, the item extras, c 0, h products, h ingredients; per product d item, q body part,
/// h type2, q count, h enchant, d chance, extras, c 0; per ingredient d item, h type2, q
/// count, h enchant, extras, c 0. An item the server has no template for has type2 0xffff.
pub fn read_multi_sell_list(body: &[u8]) -> Result<super::packets::MultiSellList> {
    use super::packets::{MultiSellEntry, MultiSellIngredient, MultiSellList, MultiSellProduct};
    let mut r = Reader::new(body);
    r.read_c()?;
    r.read_c()?;
    let list_id = r.read_d()?;
    let _kind = r.read_c()?;
    let page = r.read_d()?;
    let finished = r.read_d()? != 0;
    let page_size = r.read_d()?;
    let declared = r.read_d()?;
    r.read_c()?;
    let _chance = r.read_c()?;
    r.read_d()?;
    if declared < 0 || declared as usize > r.remaining() / 20 + 1 {
        return Err(WireError::TooLong);
    }
    let clamp = |v: i64| v.clamp(0, i64::from(i32::MAX)) as i32;
    let mut entries = Vec::with_capacity(declared as usize);
    for _ in 0..declared {
        let entry_id = r.read_d()?;
        let stackable = r.read_c()?;
        r.read_h()?;
        skip_item_extras(&mut r)?;
        r.read_c()?;
        let products_len = r.read_h()?;
        let ingredients_len = r.read_h()?;
        let mut products = Vec::with_capacity(usize::from(products_len).min(64));
        for _ in 0..products_len {
            let item_id = r.read_d()?;
            let body_part = r.read_q()? as i32;
            let type2 = r.read_h()? as i16;
            let count = clamp(r.read_q()?);
            let enchant = r.read_h()? as i16;
            let _chance = r.read_d()?;
            skip_item_extras(&mut r)?;
            r.read_c()?;
            products.push(MultiSellProduct { item_id, body_part, type2, count, enchant });
        }
        let mut ingredients = Vec::with_capacity(usize::from(ingredients_len).min(64));
        for _ in 0..ingredients_len {
            let item_id = r.read_d()?;
            let type2 = r.read_h()? as i16;
            let count = clamp(r.read_q()?);
            let enchant = r.read_h()? as i16;
            skip_item_extras(&mut r)?;
            r.read_c()?;
            ingredients.push(MultiSellIngredient { item_id, type2, count, enchant });
        }
        entries.push(MultiSellEntry { entry_id, stackable, products, ingredients });
    }
    Ok(MultiSellList { list_id, page, finished, page_size, entries })
}

/// `MultiSellChoose` of Classic: d list, d offer, q amount, h enchant, d d augment, 8 h
/// attributes, then two empty soul crystal lists.
pub fn multi_sell_choose(list_id: i32, entry_id: i32, amount: i64) -> Vec<u8> {
    let mut w = crate::wire::Writer::new();
    w.write_c(0xb0);
    w.write_d(list_id);
    w.write_d(entry_id);
    w.write_q(amount);
    w.write_h(0);
    w.write_d(0);
    w.write_d(0);
    for _ in 0..8 {
        w.write_h(0);
    }
    w.write_c(0);
    w.write_c(0);
    w.into_bytes()
}

/// `Say2` of Classic: the text, the chat type, a "share location" byte, then the target for a
/// whisper.
pub fn say2(text: &str, kind: i32, target: &str) -> Vec<u8> {
    let mut w = crate::wire::Writer::new();
    w.write_c(0x49);
    w.write_s(text);
    w.write_d(kind);
    w.write_c(0);
    if kind == 2 {
        w.write_s(target);
    }
    w.into_bytes()
}

#[cfg(test)]
mod multisell_tests {
    use super::*;

    fn extras(b: &mut Vec<u8>) {
        b.extend([0u8; 8 + 16 + 2]);
    }

    #[test]
    fn a_classic_multisell_page_reads() {
        let mut b = vec![0xd0, 0];
        b.extend(9001i32.to_le_bytes());
        b.push(0);
        b.extend(1i32.to_le_bytes());
        b.extend(1i32.to_le_bytes());
        b.extend(40i32.to_le_bytes());
        b.extend(1i32.to_le_bytes());
        b.extend([0, 0]);
        b.extend(32i32.to_le_bytes());
        b.extend(7i32.to_le_bytes());
        b.push(1);
        b.extend(0u16.to_le_bytes());
        extras(&mut b);
        b.push(0);
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(90763i32.to_le_bytes());
        b.extend(0x80i64.to_le_bytes());
        b.extend(0u16.to_le_bytes());
        b.extend(1i64.to_le_bytes());
        b.extend(0u16.to_le_bytes());
        b.extend(100i32.to_le_bytes());
        extras(&mut b);
        b.push(0);
        b.extend(57i32.to_le_bytes());
        b.extend(4u16.to_le_bytes());
        b.extend(5000i64.to_le_bytes());
        b.extend(0u16.to_le_bytes());
        extras(&mut b);
        b.push(0);
        let list = read_multi_sell_list(&b).unwrap();
        assert_eq!((list.list_id, list.page, list.finished, list.entries.len()), (9001, 1, true, 1));
        let entry = &list.entries[0];
        assert_eq!((entry.entry_id, entry.products[0].item_id, entry.ingredients[0].item_id, entry.ingredients[0].count), (7, 90763, 57, 5000));
        assert_eq!(multi_sell_choose(9001, 7, 2).len(), 1 + 4 + 4 + 8 + 2 + 8 + 16 + 2);
    }
}

pub const EX_SHOW_TELEPORT_UI: u16 = 0x217;

/// `ExRequestTeleport` (D0 0167): the teleport list's place, by id.
pub fn ex_request_teleport(id: i32) -> Vec<u8> {
    let mut w = crate::wire::Writer::new();
    w.write_c(0xd0);
    w.write_h(0x167);
    w.write_d(id);
    w.into_bytes()
}

pub const OP_MACRO_LIST: u8 = 0xe8;
/// `SendMacroList` flag that this reader sets for a Classic deletion, so the world drops the
/// macro instead of merging it.
pub const MACRO_DELETED: u8 = 0xfe;

/// `SendMacroList` of Classic: c update type (1 add or list, 2 modify, 0 delete), d macro id,
/// c count of macros, c "has a macro", then the macro: d id, S name, S description, S
/// acronym, d icon, c commands; each command c index, c type, d id, c shortcut, S text.
pub fn read_macro_list(body: &[u8]) -> Result<super::packets::SendMacroList> {
    use super::packets::{Macro, MacroCommand, SendMacroList};
    let mut r = Reader::new(body);
    r.read_c()?;
    let kind = r.read_c()?;
    let _id = r.read_d()?;
    let total_count = r.read_c()?;
    let has = r.read_c()? != 0;
    let mut macros = Vec::new();
    if has {
        let id = r.read_d()?;
        let name = r.read_s()?;
        let description = r.read_s()?;
        let acronym = r.read_s()?;
        let icon = r.read_d()?.clamp(0, 255) as u8;
        let count = r.read_c()?;
        let mut commands = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let index = r.read_c()?;
            let kind = r.read_c()?;
            let skill_id = r.read_d()?;
            let shortcut_id = r.read_c()?;
            let command = r.read_s()?;
            commands.push(MacroCommand { index, kind, skill_id, shortcut_id, command });
        }
        macros.push(Macro { id, name, description, acronym, icon, commands });
    }
    let flag = if kind == 0 { MACRO_DELETED } else { kind };
    Ok(SendMacroList { flag, revision: 0, total_count: if kind == 0 { total_count.max(1) } else { total_count }, macros })
}

/// `RequestMakeMacro` of Classic: as High Five's, but the icon is an int.
pub fn request_make_macro(entry: &super::packets::Macro) -> Vec<u8> {
    let mut w = crate::wire::Writer::new();
    w.write_c(0xcd);
    w.write_d(entry.id);
    w.write_s(&entry.name);
    w.write_s(&entry.description);
    w.write_s(&entry.acronym);
    w.write_d(i32::from(entry.icon));
    w.write_c(entry.commands.len() as u8);
    for command in &entry.commands {
        w.write_c(command.index);
        w.write_c(command.kind);
        w.write_d(command.skill_id);
        w.write_c(command.shortcut_id);
        w.write_s(&command.command);
    }
    w.into_bytes()
}

#[cfg(test)]
mod macro_tests {
    use super::*;
    use crate::game::packets::{Macro, MacroCommand};

    #[test]
    fn a_made_macro_reads_back() {
        let m = Macro { id: 0, name: "Buff".into(), description: String::new(), acronym: "BF".into(), icon: 3, commands: vec![MacroCommand { index: 1, kind: 3, skill_id: 0, shortcut_id: 0, command: "/target Inacio".into() }] };
        let sent = request_make_macro(&m);
        // The server answers with the same fields after an add header.
        let mut body = vec![OP_MACRO_LIST, 1];
        body.extend(1000i32.to_le_bytes());
        body.extend([1, 1]);
        body.extend(1000i32.to_le_bytes());
        body.extend_from_slice(&sent[5..]);
        let list = read_macro_list(&body).unwrap();
        assert_eq!(list.macros[0].id, 1000);
        assert_eq!(list.macros[0].commands[0].command, "/target Inacio");
        assert_eq!(list.macros[0].icon, 3);
    }
}

pub const OP_SHOW_BOARD: u8 = 0x7b;

/// `ShowBoard` of Classic: c show, eight top-bar links, then the page, which the server
/// prefixes with its part number and a backspace ("101\u{8}<html>…"). The second and third
/// parts of a page too long for one packet are dropped. None for a close or an empty part.
pub fn read_show_board(body: &[u8]) -> Result<Option<String>> {
    let mut r = Reader::new(body);
    r.read_c()?;
    if r.read_c()? != 1 {
        return Ok(None);
    }
    for _ in 0..8 {
        r.read_s()?;
    }
    let content = r.read_s()?;
    let (part, html) = content.split_once('\u{8}').unwrap_or(("101", content.as_str()));
    Ok((part == "101" && !html.trim().is_empty()).then(|| html.to_string()))
}

/// `RequestShowBoard` of Classic (opcode 5E, one int).
pub fn request_show_board() -> Vec<u8> {
    let mut w = crate::wire::Writer::new();
    w.write_c(0x5e);
    w.write_d(0);
    w.into_bytes()
}

// --- Combat ------------------------------------------------------------------------------

pub const OP_DIE: u8 = 0x00;
pub const OP_SPAWN_ITEM: u8 = 0x05;
pub const OP_DROP_ITEM: u8 = 0x16;
pub const OP_GET_ITEM: u8 = 0x17;
pub const OP_ATTACK: u8 = 0x33;
pub const OP_MAGIC_SKILL_USE: u8 = 0x48;
pub const OP_MAGIC_SKILL_LAUNCHED: u8 = 0x54;
pub const OP_SETUP_GAUGE: u8 = 0x6b;
pub const OP_MOVE_TO_PAWN: u8 = 0x72;

/// Classic hit flags (missed 1, blocked 2, critical 4, shot 8) as High Five's.
fn hit_flags(classic: i32) -> u8 {
    use super::packets::{HIT_CRITICAL, HIT_MISS, HIT_SHIELD, HIT_SOULSHOT};
    let mut flags = 0;
    if classic & 1 != 0 {
        flags |= HIT_MISS;
    }
    if classic & 2 != 0 {
        flags |= HIT_SHIELD;
    }
    if classic & 4 != 0 {
        flags |= HIT_CRITICAL;
    }
    if classic & 8 != 0 {
        flags |= HIT_SOULSHOT;
    }
    flags
}

/// `Attack` of Classic: d attacker, then the first hit (d target, d soulshot look, d damage, d
/// flags, d grade), d d d where the attacker stands, h further hits (d target, d damage, d
/// flags, d grade each) and d d d where the target stands.
pub fn read_attack(body: &[u8]) -> Result<super::packets::Attack> {
    use super::packets::{Attack, Hit};
    let mut r = Reader::new(body);
    r.read_c()?;
    let attacker_id = r.read_d()?;
    let target_id = r.read_d()?;
    let _shot_look = r.read_d()?;
    let damage = r.read_d()?;
    let flags = r.read_d()?;
    let _grade = r.read_d()?;
    let (x, y, z) = (r.read_d()?, r.read_d()?, r.read_d()?);
    let mut hits = vec![Hit { target_id, damage, flags: hit_flags(flags) }];
    let more = r.read_h()?;
    for _ in 0..more.min(64) {
        let target_id = r.read_d()?;
        let damage = r.read_d()?;
        let flags = r.read_d()?;
        let _grade = r.read_d()?;
        hits.push(Hit { target_id, damage, flags: hit_flags(flags) });
    }
    Ok(Attack { attacker_id, x, y, z, hits })
}

/// `MagicSkillUse` of Classic: d casting bar, d caster, d target, d skill, d level, d hit
/// time, d reuse group, d reuse, d d d caster, h 0 then h 0 or h 1 with a ground spot, d d d
/// target, then the action.
pub fn read_magic_skill_use(body: &[u8]) -> Result<super::packets::MagicSkillUse> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let _bar = r.read_d()?;
    let caster_id = r.read_d()?;
    let target_id = r.read_d()?;
    let skill_id = r.read_d()?;
    let skill_level = r.read_d()?;
    let hit_time = r.read_d()?;
    let _group = r.read_d()?;
    let reuse_delay = r.read_d()?;
    let (x, y, z) = (r.read_d()?, r.read_d()?, r.read_d()?);
    let mut positions = Vec::new();
    let _unknown = r.read_h()?;
    if r.read_h()? != 0 {
        positions.push([r.read_d()?, r.read_d()?, r.read_d()?]);
    }
    Ok(super::packets::MagicSkillUse { caster_id, target_id, skill_id, skill_level, hit_time, reuse_delay, x, y, z, extra: Vec::new(), positions })
}

/// `MagicSkillLaunched` of Classic: d casting bar, d caster, d skill, d level, d count, d
/// targets.
pub fn read_magic_skill_launched(body: &[u8]) -> Result<super::packets::MagicSkillLaunched> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let _bar = r.read_d()?;
    let caster_id = r.read_d()?;
    let skill_id = r.read_d()?;
    let skill_level = r.read_d()?;
    let count = r.read_d()?.clamp(0, 256);
    let targets = (0..count).map(|_| r.read_d()).collect::<Result<Vec<_>>>()?;
    Ok(super::packets::MagicSkillLaunched { caster_id, skill_id, skill_level, targets })
}

/// `Die` of Classic: d object, q where it may go (1 village, 2 clan hall, 4 castle, 8 fort,
/// 16 siege camp, 32 feather), d sweepable, then the feather delay and a few zeros.
pub fn read_die(body: &[u8]) -> Result<super::packets::Die> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let object_id = r.read_d()?;
    let flags = r.read_q()?;
    let sweepable = r.read_d()? != 0;
    Ok(super::packets::Die {
        object_id,
        to_village: true,
        to_hideout: flags & 2 != 0,
        to_castle: flags & 4 != 0,
        to_siege_hq: flags & 16 != 0,
        sweepable,
        to_fixed_spot: flags & 32 != 0,
    })
}

/// `MoveToPawn`: d mover, d target, d distance, d d d mover, d d d target.
pub fn read_move_to_pawn(body: &[u8]) -> Result<super::packets::MoveToPawn> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let object_id = r.read_d()?;
    let target_id = r.read_d()?;
    let distance = r.read_d()?;
    let (x, y, z) = (r.read_d()?, r.read_d()?, r.read_d()?);
    Ok(super::packets::MoveToPawn { object_id, target_id, distance, x, y, z })
}

fn clamp_count(count: i64) -> i32 {
    count.clamp(0, i64::from(i32::MAX)) as i32
}

/// `SpawnItem` of Classic: d object, d item, d d d, d stackable, q count, d 0, then the
/// enchant and two flags.
pub fn read_spawn_item(body: &[u8]) -> Result<super::packets::SpawnItem> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let object_id = r.read_d()?;
    let item_id = r.read_d()?;
    let (x, y, z) = (r.read_d()?, r.read_d()?, r.read_d()?);
    let stackable = r.read_d()? != 0;
    let count = clamp_count(r.read_q()?);
    Ok(super::packets::SpawnItem { object_id, item_id, x, y, z, stackable, count, heading: 0 })
}

/// `DropItem` of Classic: d dropper, d object, d item, d d d, c stackable, q count, then
/// the enchant and two flags.
pub fn read_drop_item(body: &[u8]) -> Result<super::packets::DropItem> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let player_id = r.read_d()?;
    let object_id = r.read_d()?;
    let item_id = r.read_d()?;
    let (x, y, z) = (r.read_d()?, r.read_d()?, r.read_d()?);
    let stackable = r.read_c()? != 0;
    let count = clamp_count(r.read_q()?);
    Ok(super::packets::DropItem { player_id, object_id, item_id, x, y, z, stackable, count, heading: 0 })
}

/// `SetupGauge`: d object, d colour, d time, d full time. Only the player's own counts.
pub fn read_setup_gauge(body: &[u8]) -> Result<(i32, super::packets::SetupGauge)> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let object_id = r.read_d()?;
    let color = r.read_d()?;
    let time = r.read_d()?;
    let max_time = r.read_d().unwrap_or(time);
    Ok((object_id, super::packets::SetupGauge { color, time, max_time }))
}

#[cfg(test)]
mod combat_tests {
    use super::*;

    #[test]
    fn a_classic_attack_reads_its_hits() {
        let mut b = vec![OP_ATTACK];
        for v in [10, 20, 0, 133, 4 | 8, 0, 100, 200, -300] {
            b.extend((v as i32).to_le_bytes());
        }
        b.extend(1u16.to_le_bytes());
        for v in [21, 0, 1, 0, 110, 210, -310] {
            b.extend((v as i32).to_le_bytes());
        }
        let a = read_attack(&b).unwrap();
        assert_eq!((a.attacker_id, a.hits.len(), a.hits[0].damage, a.hits[1].target_id), (10, 2, 133, 21));
        assert!(!a.hits[0].miss() && a.hits[1].miss());
    }

    #[test]
    fn a_classic_skill_use_and_death_read() {
        let mut b = vec![OP_MAGIC_SKILL_USE];
        for v in [0, 10, 20, 1177, 5, 1200, -1, 3000, 1, 2, 3] {
            b.extend((v as i32).to_le_bytes());
        }
        b.extend([0, 0, 0, 0]);
        for v in [4, 5, 6, 0, 0] {
            b.extend((v as i32).to_le_bytes());
        }
        let m = read_magic_skill_use(&b).unwrap();
        assert_eq!((m.caster_id, m.target_id, m.skill_id, m.hit_time, m.reuse_delay), (10, 20, 1177, 1200, 3000));
        let mut d = vec![OP_DIE];
        d.extend(7i32.to_le_bytes());
        d.extend(1i64.to_le_bytes());
        d.extend(1i32.to_le_bytes());
        d.extend([0u8; 17]);
        let die = read_die(&d).unwrap();
        assert!(die.to_village && die.sweepable && die.object_id == 7);
    }
}

// --- Auto-hunt -----------------------------------------------------------------------------

pub const EX_AUTO_PLAY_SETTING: u16 = 0x21f;

/// Classic's auto-hunt settings, which the server keeps per character and sends at login
/// (`ExAutoPlaySettingSend`, FE 21F) and the client changes with `ExAutoPlaySetting` (D0 177).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AutoPlaySetting {
    pub options: i16,
    pub active: bool,
    pub pick_up: bool,
    pub next_target_mode: i16,
    pub short_range: bool,
    pub potion_percent: i32,
    pub pet_potion_percent: i32,
    pub respectful: bool,
}

pub fn read_auto_play_setting(body: &[u8]) -> Result<AutoPlaySetting> {
    let mut r = Reader::new(body);
    r.read_c()?;
    r.read_h()?;
    Ok(AutoPlaySetting {
        options: r.read_h()? as i16,
        active: r.read_c()? != 0,
        pick_up: r.read_c()? != 0,
        next_target_mode: r.read_h()? as i16,
        short_range: r.read_c()? != 0,
        potion_percent: r.read_d()?,
        pet_potion_percent: r.read_d().unwrap_or(0),
        respectful: r.read_c().unwrap_or(0) != 0,
    })
}

pub fn ex_auto_play_setting(s: &AutoPlaySetting) -> Vec<u8> {
    let mut w = crate::wire::Writer::new();
    w.write_c(0xd0);
    w.write_h(0x177);
    w.write_h(s.options as u16);
    w.write_c(u8::from(s.active));
    w.write_c(u8::from(s.pick_up));
    w.write_h(s.next_target_mode as u16);
    w.write_c(u8::from(s.short_range));
    w.write_d(s.potion_percent);
    w.write_d(s.pet_potion_percent);
    w.write_c(u8::from(s.respectful));
    w.into_bytes()
}

#[cfg(test)]
mod auto_play_tests {
    use super::*;

    #[test]
    fn the_login_setting_reads_and_writes_back() {
        let body = [0xfe, 0x1f, 0x02, 0x10, 0x00, 1, 1, 0, 0, 1, 50, 0, 0, 0, 0, 0, 0, 0, 1];
        let s = read_auto_play_setting(&body).unwrap();
        assert!(s.active && s.pick_up && s.short_range && s.respectful);
        assert_eq!((s.options, s.potion_percent), (16, 50));
        let sent = ex_auto_play_setting(&AutoPlaySetting { active: false, ..s });
        assert_eq!(&sent[..3], &[0xd0, 0x77, 0x01]);
        assert_eq!(sent[5], 0);
        assert_eq!(sent.len(), body.len());
    }
}

// --- NPC shops (buy lists) ---------------------------------------------------------------

pub const EX_BUY_SELL_LIST: u16 = 0xb8;

/// `ExAutoSoulShot` (FE 0C): item id, on/off, shot type.
pub const EX_AUTO_SOUL_SHOT: u16 = 0x0c;

/// `ExRequestActivateAutoShortcut` (D0 171): shortcut slot (page × 12 + place) and on/off; the
/// server's auto-hunt then uses that skill (attacks on the target, buffs when they run out).
pub fn request_activate_auto_shortcut(slot: i16, active: bool) -> Vec<u8> {
    let mut w = crate::wire::Writer::new();
    w.write_c(0xd0);
    w.write_h(0x171);
    w.write_h(slot as u16);
    w.write_c(u8::from(active));
    w.into_bytes()
}

/// `RequestAutoSoulShot` (D0 0D): item id, on/off and the shot type (0 soulshot, 1 spiritshot,
/// 2 beast soulshot, 3 beast spiritshot), which Classic reads and echoes.
pub fn request_auto_soul_shot(item_id: i32, enable: bool, kind: i32) -> Vec<u8> {
    let mut w = crate::wire::Writer::new();
    w.write_c(0xd0);
    w.write_h(0x0d);
    w.write_d(item_id);
    w.write_d(i32::from(enable));
    w.write_d(kind);
    w.into_bytes()
}

/// `ExBuySellList` (FE B8): the shop's buy side (type 0) is d 0, q adena, d list id, d bag
/// slots, h count and per product the inventory item layout then q price. The sell side (type
/// 1) is not read.
pub fn read_buy_list(body: &[u8]) -> Result<Option<super::packets::ShopList>> {
    let mut r = Reader::new(body);
    r.read_c()?;
    r.read_h()?;
    if r.read_d()? != 0 {
        return Ok(None);
    }
    let money = r.read_q()?;
    let list_id = r.read_d()?;
    r.read_d()?;
    let count = r.read_h()?;
    let mut items = Vec::with_capacity(usize::from(count).min(1024));
    for _ in 0..count {
        let item = read_item(&mut r)?;
        let price = r.read_q()?;
        items.push(super::packets::PricedItem {
            item: super::packets::TradeItem {
                type1: 0,
                object_id: item.object_id,
                item_id: item.item_id,
                count: item.count,
                type2: item.type2,
                custom_type1: item.custom_type1,
                body_part: item.body_part,
                enchant: item.enchant,
                custom_type2: 0,
            },
            price: i32::try_from(price).unwrap_or(i32::MAX),
        });
    }
    Ok(Some(super::packets::ShopList { money: i32::try_from(money).unwrap_or(i32::MAX), list_id, items }))
}

#[cfg(test)]
mod buy_list_tests {
    use super::*;

    #[test]
    fn reads_the_buy_side_of_an_npc_shop_and_skips_the_sell_side() {
        let mut b = vec![0xfe, 0xb8, 0x00];
        b.extend(0i32.to_le_bytes());
        b.extend(12_345i64.to_le_bytes());
        b.extend(9001i32.to_le_bytes());
        b.extend(80i32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        // item: mask, oid, id, loc, count, type2, ctype1, equipped, bodypart, enchant, mana, c, time, c, c, c
        b.extend(0u16.to_le_bytes());
        b.extend(0i32.to_le_bytes());
        b.extend(1835i32.to_le_bytes());
        b.push(0);
        b.extend(0i64.to_le_bytes());
        b.extend([5, 0]);
        b.extend(0u16.to_le_bytes());
        b.extend(0i64.to_le_bytes());
        b.extend(0u16.to_le_bytes());
        b.extend((-1i32).to_le_bytes());
        b.push(0);
        b.extend((-9999i32).to_le_bytes());
        b.extend([1, 0, 0]);
        b.extend(15i64.to_le_bytes());
        let list = read_buy_list(&b).unwrap().unwrap();
        assert_eq!((list.money, list.list_id, list.items.len()), (12_345, 9001, 1));
        assert_eq!((list.items[0].item.item_id, list.items[0].price), (1835, 15));
        let mut sell = vec![0xfe, 0xb8, 0x00];
        sell.extend(1i32.to_le_bytes());
        assert!(read_buy_list(&sell).unwrap().is_none());
    }
}

pub const OP_SYSTEM_MESSAGE: u8 = 0x62;

/// Classic `SystemMessage` (0x62): h id, c count, then per argument a type byte and its value
/// (text, int, skill id + level + sub-level, short, long, three ints, byte).
pub fn read_system_message(body: &[u8]) -> crate::wire::Result<crate::game::packets::SystemMessage> {
    use crate::game::packets::{SystemMessage, SystemMessageArg};
    let mut r = crate::wire::Reader::new(body);
    r.read_c()?;
    let id = i32::from(r.read_h()?);
    let count = r.read_c()?;
    let mut args = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let kind = r.read_c()?;
        let arg = match kind {
            0 | 12 => SystemMessageArg::Text(r.read_s()?),
            1 | 11 => SystemMessageArg::Number(r.read_d()?),
            2 => SystemMessageArg::NpcName(r.read_d()?),
            3 => SystemMessageArg::ItemName(r.read_d()?),
            4 => {
                let id = r.read_d()?;
                let level = i32::from(r.read_h()?);
                r.read_h()?;
                SystemMessageArg::SkillName { id, level }
            }
            5 => SystemMessageArg::CastleName(i32::from(r.read_h()?)),
            10 | 13 | 15 => SystemMessageArg::Number(i32::from(r.read_h()?)),
            6 => SystemMessageArg::Text(r.read_q()?.to_string()),
            7 | 16 => {
                let (x, y, z) = (r.read_d()?, r.read_d()?, r.read_d()?);
                SystemMessageArg::Text(format!("{x}, {y}, {z}"))
            }
            9 | 20 | 24 | 26 => SystemMessageArg::Number(i32::from(r.read_c()?)),
            other => SystemMessageArg::Unknown { kind: i32::from(other) },
        };
        args.push(arg);
    }
    Ok(SystemMessage { id, args })
}

#[cfg(test)]
mod system_message_tests {
    #[test]
    fn reads_a_classic_system_message() {
        // id 35 (hit for damage), int 123, npc 20001, long 5.
        let mut body = vec![0x62, 35, 0, 3, 1];
        body.extend_from_slice(&123i32.to_le_bytes());
        body.push(2);
        body.extend_from_slice(&(1_000_000 + 20001i32).to_le_bytes());
        body.push(6);
        body.extend_from_slice(&5i64.to_le_bytes());
        let message = super::read_system_message(&body).unwrap();
        assert_eq!(message.id, 35);
        assert_eq!(message.args.len(), 3);
        assert_eq!(message.args[2], crate::game::packets::SystemMessageArg::Text("5".into()));
    }
}
