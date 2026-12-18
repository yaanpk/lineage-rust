//! Classic lobby (L2JMobius Classic 3.5, protocol 286/306).
//!
//! Classic clients reuse the High Five packet numbers in the lobby but change three things:
//! the `VersionCheck` key packet grows to 26 bytes, the character list and `CharSelected`
//! carry wider fields (SP as a long, 60 paperdoll slots plus 9 visual ids, vitality and
//! hero flags), and `EnterWorld` must carry its 104 byte tracert/payload block.
//! Every layout here was read from the server's own `writeImpl`/`readImpl` bytecode.

use super::high_five::{CharSelectEntryHighFive, CharSelectionInfoHighFive, CharacterSelectedHighFive, PetSummary};
use super::packets::CharSelectEntry;
use crate::wire::{Reader, Result, WireError, Writer};

pub const OP_KEY_PACKET: u8 = 0x2e;
pub const KEY_PACKET_LEN: usize = 26;
pub const OP_ENTER_WORLD: u8 = 0x11;

/// `CharSelectionInfo` writes `PAPERDOLL_ORDER` (60 slots) then `PAPERDOLL_ORDER_VISUAL_ID` (9).
pub const PAPERDOLL_SLOTS: usize = 60;
pub const VISUAL_SLOTS: usize = 9;

/// Paperdoll indices shared with High Five; the first 26 Classic slots follow the H5 order.
const H5_SLOTS: usize = super::high_five::PAPERDOLL_SLOTS;
const C4_SLOTS: usize = super::high_five::CHAR_SELECT_PAPERDOLL_C4_SLOTS;

/// Fixed bytes of one character, not counting its three strings.
const CHARACTER_FIXED_BYTES: usize = 534;

/// Is this `VersionCheck` the server refusing our protocol revision?
pub fn key_packet_is_protocol_refusal(body: &[u8]) -> bool {
    body.len() >= 2 && body[0] == OP_KEY_PACKET && body[1] == 0
}

/// The 8 dynamic key bytes of an accepted Classic `VersionCheck`.
///
/// Layout: op, result, key[8], encryption(d), server id(d), 1(c), 0(d), list type(c), 0(c), 0(c).
pub fn key_from_key_packet(body: &[u8]) -> Option<[u8; 8]> {
    if body.len() < KEY_PACKET_LEN || body[0] != OP_KEY_PACKET || body[1] != 1 {
        return None;
    }
    body[2..10].try_into().ok()
}

/// Whether the server encrypts game packets: the int right after the key carries
/// L2JMobius' `PacketEncryption` setting. With it off, both sides talk in plain text.
pub fn encryption_enabled(body: &[u8]) -> bool {
    body.get(10..14).is_none_or(|flag| flag != [0, 0, 0, 0])
}

/// `LoginFail` (0x0a) is also how L2JMobius Classic says the `AuthLogin` worked:
/// `LoginFail.LOGIN_SUCCESS` writes success = -1, reason = 0, right before the character list.
pub fn login_fail_is_success(body: &[u8]) -> bool {
    body.get(1..5).is_some_and(|success| i32::from_le_bytes([success[0], success[1], success[2], success[3]]) == -1)
}

/// Reason code of a real `LoginFail` (1 system error, 2/3 wrong password, 7 account in use...).
pub fn login_fail_reason(body: &[u8]) -> Option<i32> {
    body.get(5..9).map(|r| i32::from_le_bytes([r[0], r[1], r[2], r[3]]))
}

/// High Five shaped key packet built from a Classic one, so the existing cipher code applies.
pub fn as_high_five_key_packet(body: &[u8]) -> Option<Vec<u8>> {
    key_from_key_packet(body)?;
    Some(body[..super::HIGH_FIVE_KEY_PACKET_LEN].to_vec())
}

/// `EnterWorld` (0x11): 5×4 tracert bytes, 4 ints, 64 bytes, 1 int. The server reads all of
/// it, so an opcode-only packet underflows there.
/// `RequestShortcutReg` of L2JMobius Classic: d(type) d(slot + page * 12) c(auto use) d(id)
/// h(level) h(sub level) d(character type).
pub fn request_shortcut_reg(kind: i32, slot: i32, id: i32, level: i32, character_type: i32) -> Vec<u8> {
    let mut w = Writer::new();
    w.write_c(0x3d);
    w.write_d(kind);
    w.write_d(slot);
    w.write_c(0);
    w.write_d(id);
    w.write_h(level.clamp(0, i32::from(u16::MAX)) as u16);
    w.write_h(0);
    w.write_d(character_type);
    w.into_bytes()
}

pub fn enter_world() -> Vec<u8> {
    let mut w = Writer::new();
    w.write_c(OP_ENTER_WORLD);
    w.write_b(&[0u8; 20]);
    for _ in 0..4 {
        w.write_d(0);
    }
    w.write_b(&[0u8; 64]);
    w.write_d(0);
    w.into_bytes()
}

/// `CharSelectionInfo` (0x09) as sent by L2JMobius Classic.
pub fn read_char_select_info(body: &[u8]) -> Result<CharSelectionInfoHighFive> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let declared = r.read_d()?;
    let max_slots = r.read_d()?;
    r.read_c()?; // list full
    r.read_c()?; // 1
    r.read_d()?; // 2
    r.read_c()?; // 0
    r.read_c()?; // 0
    let count = usize::try_from(declared).unwrap_or(0);
    if count.saturating_mul(CHARACTER_FIXED_BYTES + 6) > r.remaining() {
        return Err(WireError::Short);
    }
    let mut characters = Vec::with_capacity(count);
    for _ in 0..count {
        let name = r.read_s()?;
        let char_id = r.read_d()?;
        let login = r.read_s()?;
        let session_key = r.read_d()?;
        let clan_id = r.read_d()?;
        r.read_d()?;
        let sex = r.read_d()?;
        let race = r.read_d()?;
        let base_class_id = r.read_d()?;
        let _server_id = r.read_d()?;
        let x = r.read_d()?;
        let y = r.read_d()?;
        let z = r.read_d()?;
        let hp = r.read_f()?;
        let mp = r.read_f()?;
        let sp = r.read_q()?;
        let exp = r.read_q()?;
        let exp_percent = r.read_f()?;
        let level = r.read_d()?;
        let karma = r.read_d()?;
        let pk_kills = r.read_d()?;
        let pvp_kills = r.read_d()?;
        for _ in 0..9 {
            r.read_d()?;
        }
        let mut slots = [0i32; PAPERDOLL_SLOTS];
        for slot in &mut slots {
            *slot = r.read_d()?;
        }
        for _ in 0..VISUAL_SLOTS {
            r.read_d()?;
        }
        for _ in 0..5 {
            r.read_h()?;
        }
        let hair_style = r.read_d()?;
        let hair_color = r.read_d()?;
        let face = r.read_d()?;
        let max_hp = r.read_f()?;
        let max_mp = r.read_f()?;
        let delete_days = r.read_d()?;
        let class_id = r.read_d()?;
        let last_used = r.read_d()?;
        let enchant_effect = r.read_c()?;
        let augmentation = r.read_d()?;
        r.read_d()?; // second augmentation option
        let pet = PetSummary { id: r.read_d()?, level: r.read_d()?, max_food: r.read_d()?, food: r.read_d()? };
        r.read_d()?;
        let pet_max_hp = r.read_f()?;
        let pet_max_mp = r.read_f()?;
        let vitality = r.read_d()?;
        r.read_d()?; // vitality rate ×100
        r.read_d()?; // vitality items used
        r.read_d()?; // available (access level != -100)
        r.read_c()?; // noble
        r.read_c()?; // hero
        r.read_c()?; // hair accessory enabled
        r.read_d()?;
        r.read_d()?; // last access, seconds
        let mut paperdoll_items = [0i32; H5_SLOTS];
        paperdoll_items.copy_from_slice(&slots[..H5_SLOTS]);
        let mut visible = [0i32; C4_SLOTS];
        visible.copy_from_slice(&slots[..C4_SLOTS]);
        let entry = CharSelectEntry {
            name,
            char_id,
            login,
            clan_id,
            sex,
            race,
            base_class_id,
            active: last_used,
            x,
            y,
            z,
            hp,
            mp,
            sp: i32::try_from(sp).unwrap_or(i32::MAX),
            exp,
            level,
            karma,
            paperdoll_objects: [0; C4_SLOTS],
            paperdoll_items: visible,
            hair_style,
            hair_color,
            face,
            max_hp,
            max_mp,
            delete_days,
            class_id,
            last_used,
            enchant_effect,
        };
        characters.push(CharSelectEntryHighFive {
            entry,
            session_key,
            exp_percent,
            pk_kills,
            pvp_kills,
            paperdoll_items,
            augmentation,
            pet,
            pet_max_hp,
            pet_max_mp,
            vitality,
        });
    }
    Ok(CharSelectionInfoHighFive { max_slots, characters })
}

/// `CharSelected` (0x0b) as sent by L2JMobius Classic.
pub fn read_character_selected(body: &[u8]) -> Result<CharacterSelectedHighFive> {
    let mut r = Reader::new(body);
    r.read_c()?;
    let name = r.read_s()?;
    let char_id = r.read_d()?;
    let title = r.read_s()?;
    let session_id = r.read_d()?;
    let clan_id = r.read_d()?;
    r.read_d()?;
    let sex = r.read_d()?;
    let race = r.read_d()?;
    let class_id = r.read_d()?;
    r.read_d()?; // 1
    let x = r.read_d()?;
    let y = r.read_d()?;
    let z = r.read_d()?;
    let hp = r.read_f()?;
    let mp = r.read_f()?;
    let sp = r.read_q()?;
    let exp = r.read_q()?;
    let level = r.read_d()?;
    let karma = r.read_d()?;
    let pk_kills = r.read_d()?;
    let game_minutes = r.read_d()?;
    r.read_d()?;
    let base_class_id = r.read_d()?;
    Ok(CharacterSelectedHighFive {
        name,
        char_id,
        title,
        session_id,
        clan_id,
        sex,
        race,
        class_id,
        x,
        y,
        z,
        hp,
        mp,
        sp: i32::try_from(sp).unwrap_or(i32::MAX),
        exp,
        level,
        karma,
        pk_kills,
        attributes: [0; 6],
        game_minutes,
        base_class_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn key_packet(key: [u8; 8]) -> Vec<u8> {
        let mut w = Writer::new();
        w.write_c(OP_KEY_PACKET);
        w.write_c(1);
        w.write_b(&key);
        w.write_d(1);
        w.write_d(1);
        w.write_c(1);
        w.write_d(0);
        w.write_c(0);
        w.write_c(0);
        w.write_c(0);
        w.into_bytes()
    }

    /// One character exactly as `CharSelectionInfo.writeImpl` lays it out.
    fn write_character(w: &mut Writer, name: &str, level: i32) {
        w.write_s(name);
        w.write_d(268_435_457);
        w.write_s("conta");
        w.write_d(77);
        w.write_d(0);
        w.write_d(0);
        w.write_d(1); // sex
        w.write_d(2); // race
        w.write_d(10); // base class
        w.write_d(1); // server id
        w.write_d(-71_338);
        w.write_d(258_271);
        w.write_d(-3_104);
        w.write_f(100.0);
        w.write_f(50.0);
        w.write_q(5_000_000_000); // sp, wider than i32
        w.write_q(123_456);
        w.write_f(0.25);
        w.write_d(level);
        w.write_d(-5);
        w.write_d(3);
        w.write_d(4);
        for _ in 0..9 {
            w.write_d(0);
        }
        for slot in 0..PAPERDOLL_SLOTS as i32 {
            w.write_d(1000 + slot);
        }
        for _ in 0..VISUAL_SLOTS {
            w.write_d(0);
        }
        for _ in 0..5 {
            w.write_h(0);
        }
        w.write_d(2);
        w.write_d(1);
        w.write_d(0);
        w.write_f(500.0);
        w.write_f(300.0);
        w.write_d(0); // delete timer
        w.write_d(11); // class
        w.write_d(1); // active
        w.write_c(16);
        w.write_d(0);
        w.write_d(0);
        for _ in 0..5 {
            w.write_d(0);
        }
        w.write_f(0.0);
        w.write_f(0.0);
        w.write_d(140_000);
        w.write_d(100);
        w.write_d(0);
        w.write_d(1);
        w.write_c(0);
        w.write_c(0);
        w.write_c(1);
        w.write_d(0);
        w.write_d(1_700_000_000);
    }

    fn char_list(names: &[(&str, i32)]) -> Vec<u8> {
        let mut w = Writer::new();
        w.write_c(0x09);
        w.write_d(names.len() as i32);
        w.write_d(7);
        w.write_c(0);
        w.write_c(1);
        w.write_d(2);
        w.write_c(0);
        w.write_c(0);
        for (name, level) in names {
            write_character(&mut w, name, *level);
        }
        w.into_bytes()
    }

    #[test]
    fn key_packet_is_26_bytes_and_yields_the_key() {
        let body = key_packet([1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(body.len(), KEY_PACKET_LEN);
        assert_eq!(key_from_key_packet(&body), Some([1, 2, 3, 4, 5, 6, 7, 8]));
        let h5 = as_high_five_key_packet(&body).unwrap();
        assert!(super::super::GameCrypt::from_key_packet_high_five(&h5).is_ok());
        let mut refused = body.clone();
        refused[1] = 0;
        assert!(key_packet_is_protocol_refusal(&refused));
        assert_eq!(key_from_key_packet(&refused), None);
        assert_eq!(key_from_key_packet(&body[..23]), None);
    }

    #[test]
    fn login_fail_with_minus_one_is_the_success_notice() {
        let mut w = Writer::new();
        w.write_c(0x0a);
        w.write_d(-1);
        w.write_d(0);
        assert!(login_fail_is_success(&w.into_bytes()));
        let mut w = Writer::new();
        w.write_c(0x0a);
        w.write_d(0);
        w.write_d(7);
        let refused = w.into_bytes();
        assert!(!login_fail_is_success(&refused));
        assert_eq!(login_fail_reason(&refused), Some(7));
    }

    #[test]
    fn reads_the_packet_encryption_flag() {
        let mut body = key_packet([1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(encryption_enabled(&body));
        body[10..14].copy_from_slice(&0i32.to_le_bytes());
        assert!(!encryption_enabled(&body));
    }

    #[test]
    fn reads_the_classic_character_list() {
        let info = read_char_select_info(&char_list(&[("DEATHgg", 80), ("Gait", 77)])).unwrap();
        assert_eq!(info.max_slots, 7);
        assert_eq!(info.characters.len(), 2);
        let first = &info.characters[0];
        assert_eq!(first.entry.name, "DEATHgg");
        assert_eq!(first.entry.level, 80);
        assert_eq!(first.entry.login, "conta");
        assert_eq!(first.entry.class_id, 11);
        assert_eq!(first.entry.sp, i32::MAX);
        assert_eq!(first.entry.exp, 123_456);
        assert_eq!(first.session_key, 77);
        assert_eq!(first.pvp_kills, 4);
        assert_eq!(first.vitality, 140_000);
        assert_eq!(first.paperdoll_items[0], 1000);
        assert_eq!(first.paperdoll_items[25], 1025);
        assert_eq!(first.entry.enchant_effect, 16);
        assert_eq!(info.characters[1].entry.name, "Gait");
    }

    #[test]
    fn fixed_size_matches_the_writer() {
        let one = char_list(&[("A", 1)]);
        let strings = 2 * ("A".len() + 1) + 2 * ("conta".len() + 1);
        assert_eq!(one.len() - 17 - strings, CHARACTER_FIXED_BYTES);
    }

    #[test]
    fn empty_and_truncated_lists() {
        assert!(read_char_select_info(&char_list(&[])).unwrap().characters.is_empty());
        let full = char_list(&[("A", 1)]);
        assert!(read_char_select_info(&full[..full.len() - 1]).is_err());
        let mut lying = char_list(&[]);
        lying[1] = 50;
        assert!(read_char_select_info(&lying).is_err());
    }

    #[test]
    fn reads_char_selected() {
        let mut w = Writer::new();
        w.write_c(0x0b);
        w.write_s("DEATHgg");
        w.write_d(268_435_457);
        w.write_s("titulo");
        w.write_d(77);
        w.write_d(0);
        w.write_d(0);
        w.write_d(0);
        w.write_d(0);
        w.write_d(12);
        w.write_d(1);
        w.write_d(1);
        w.write_d(2);
        w.write_d(3);
        w.write_f(1.0);
        w.write_f(2.0);
        w.write_q(99);
        w.write_q(1000);
        w.write_d(80);
        w.write_d(0);
        w.write_d(23);
        w.write_d(1440);
        w.write_d(0);
        w.write_d(12);
        w.write_b(&[0; 16]);
        for _ in 0..8 {
            w.write_d(0);
        }
        w.write_b(&[0; 28]);
        w.write_d(0);
        let selected = read_character_selected(&w.into_bytes()).unwrap();
        assert_eq!(selected.name, "DEATHgg");
        assert_eq!(selected.title, "titulo");
        assert_eq!(selected.class_id, 12);
        assert_eq!((selected.x, selected.y, selected.z), (1, 2, 3));
        assert_eq!(selected.sp, 99);
        assert_eq!(selected.level, 80);
        assert_eq!(selected.pk_kills, 23);
        assert_eq!(selected.game_minutes, 1440);
    }

    #[test]
    fn enter_world_carries_the_full_block() {
        let packet = enter_world();
        assert_eq!(packet[0], OP_ENTER_WORLD);
        assert_eq!(packet.len(), 1 + 20 + 16 + 64 + 4);
    }
}
