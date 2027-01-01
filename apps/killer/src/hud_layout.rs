//! Where the player put each part of the phone HUD: an offset from its default place, a size
//! and a transparency, in two profiles ("HUD 1" and "HUD 2"), saved as JSON next to the
//! client so a reinstall of the same files keeps it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use egui::emath::TSTransform;
use egui::{Align2, Rect, Vec2, vec2};
use serde::{Deserialize, Serialize};

pub const FILE_NAME: &str = "mobile_hud.json";
pub const MIN_SCALE: f32 = 0.5;
pub const MAX_SCALE: f32 = 2.0;
pub const MIN_ALPHA: f32 = 0.2;

/// A part of the HUD that moves as one piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Elem {
    Status,
    Buffs,
    Target,
    Radar,
    Menu,
    /// One shortcut slot of the wheel, each moved on its own.
    Slot(u8),
    Attack,
    Actions,
    Bar,
    Chat,
}

impl Elem {
    pub fn all() -> Vec<Elem> {
        let mut all = vec![Elem::Status, Elem::Buffs, Elem::Target, Elem::Radar, Elem::Menu];
        all.extend((0..crate::mobile_hud::WHEEL_SLOTS as u8).map(Elem::Slot));
        all.extend([Elem::Attack, Elem::Actions, Elem::Bar, Elem::Chat]);
        all
    }

    pub fn key(self) -> String {
        if let Elem::Slot(i) = self {
            return format!("slot{i}");
        }
        match self {
            Elem::Slot(_) => unreachable!(),
            Elem::Status => "status",
            Elem::Buffs => "buffs",
            Elem::Target => "target",
            Elem::Radar => "radar",
            Elem::Menu => "menu",

            Elem::Attack => "attack",
            Elem::Actions => "actions",
            Elem::Bar => "bar",
            Elem::Chat => "chat",
        }
        .to_string()
    }

    pub fn label(self) -> String {
        if let Elem::Slot(i) = self {
            return format!("Atalho {}", i + 1);
        }
        match self {
            Elem::Slot(_) => unreachable!(),
            Elem::Status => "Status (HP/MP)",
            Elem::Buffs => "Buffs",
            Elem::Target => "Alvo",
            Elem::Radar => "Minimapa",
            Elem::Menu => "Botões do menu",

            Elem::Attack => "Botão Atacar",
            Elem::Actions => "Botões redondos",
            Elem::Bar => "Barra rápida",
            Elem::Chat => "Chat",
        }
        .to_string()
    }

    /// The egui area ids the part is drawn in.
    pub fn area_ids(self) -> Vec<egui::Id> {
        match self {
            Elem::Status => vec![egui::Id::new("m_status")],
            Elem::Buffs => vec![egui::Id::new("m_buffs")],
            Elem::Target => vec![egui::Id::new("m_target")],
            Elem::Radar => vec![egui::Id::new("m_radar")],
            Elem::Menu => vec![egui::Id::new("m_menu")],
            Elem::Slot(i) => vec![egui::Id::new(("m_slot", usize::from(i)))],
            Elem::Attack => vec![egui::Id::new("m_attack")],
            Elem::Actions => {
                let mut ids: Vec<egui::Id> = ["m_actions", "m_act_ctrl", "m_act_shift", "m_act_target", "m_act_pickup", "m_act_pvp", "m_act_lock"].into_iter().map(egui::Id::new).collect();
                ids.extend((0..crate::mobile_hud::SHORTCUT_PAGES).map(|page| egui::Id::new(("m_page", page))));
                ids
            }
            Elem::Bar => vec![egui::Id::new("m_bar")],
            Elem::Chat => vec![egui::Id::new("m_chat"), egui::Id::new("m_sysmsg")],
        }
    }

    /// The point of the part that stays put when it grows or shrinks: the corner or edge of
    /// the screen it sits against.
    fn anchor(self) -> Align2 {
        match self {
            Elem::Status | Elem::Buffs => Align2::LEFT_TOP,
            Elem::Target => Align2::CENTER_TOP,
            Elem::Radar | Elem::Menu => Align2::RIGHT_TOP,
            Elem::Slot(_) | Elem::Attack => Align2::CENTER_CENTER,
            Elem::Actions => Align2::RIGHT_BOTTOM,
            Elem::Bar => Align2::CENTER_BOTTOM,
            Elem::Chat => Align2::LEFT_BOTTOM,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
    pub alpha: f32,
    /// Taken off the screen with the editor's bin; added back from its list.
    #[serde(default)]
    pub hidden: bool,
}

impl Default for Place {
    fn default() -> Self {
        Place { dx: 0.0, dy: 0.0, scale: 1.0, alpha: 1.0, hidden: false }
    }
}

impl Place {
    fn sane(mut self) -> Self {
        let finite = |v: f32, or: f32| if v.is_finite() { v } else { or };
        self.dx = finite(self.dx, 0.0).clamp(-4000.0, 4000.0);
        self.dy = finite(self.dy, 0.0).clamp(-4000.0, 4000.0);
        self.scale = finite(self.scale, 1.0).clamp(MIN_SCALE, MAX_SCALE);
        self.alpha = finite(self.alpha, 1.0).clamp(MIN_ALPHA, 1.0);
        self
    }

    /// Maps the part's default rect (in points) to where it is drawn.
    pub fn transform(&self, elem: Elem, bounds: Rect) -> TSTransform {
        let pivot = elem.anchor().pos_in_rect(&bounds);
        TSTransform::new(pivot.to_vec2() * (1.0 - self.scale) + vec2(self.dx, self.dy), self.scale)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default)]
    pub places: BTreeMap<String, Place>,
}

impl Profile {
    pub fn get(&self, elem: Elem) -> Place {
        self.places.get(&elem.key()).copied().unwrap_or_default()
    }

    pub fn set(&mut self, elem: Elem, place: Place) {
        let place = place.sane();
        if place == Place::default() {
            self.places.remove(&elem.key());
        } else {
            self.places.insert(elem.key(), place);
        }
    }
}

/// The current default arrangement (2: the phone clients' compact HUD).
pub const LAYOUT_VERSION: u32 = 2;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HudLayout {
    /// Which default arrangement the saved moves were made against; moves made against an
    /// older one are dropped, since its parts were elsewhere.
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub profiles: [Profile; 2],
    #[serde(default)]
    pub active: usize,
    /// The padlock open: the phone's status and navigation bars stay on screen. Locked (the
    /// default) the game takes the whole screen and a swipe only peeks at them.
    #[serde(default)]
    pub show_system_bars: bool,
    /// The system message box above the chat is hidden (it shows by default, as on the PC).
    #[serde(default)]
    pub hide_system_box: bool,
    /// Graphics quality: 0 média (default), 1 baixa, 2 alta.
    #[serde(default)]
    pub graphics: u8,
    /// How fast dragging turns the camera, in percent; 0 means the default 100.
    #[serde(default)]
    pub camera_speed: u16,
    /// How the character walks: 0 tapping the ground and the joystick, 1 the joystick only,
    /// 2 tapping only (no joystick).
    #[serde(default)]
    pub walk_mode: u8,
    /// Shortcut pages whose skills the auto-hunt uses, one bit per page; 0 means page 1.
    #[serde(default)]
    pub auto_pages: u16,
}

impl HudLayout {
    pub fn path(client_root: &Path) -> PathBuf {
        client_root.join(FILE_NAME)
    }

    pub fn load(path: &Path) -> HudLayout {
        let Ok(text) = std::fs::read_to_string(path) else { return HudLayout::default() };
        match serde_json::from_str::<HudLayout>(&text) {
            Ok(mut layout) => {
                if layout.version < LAYOUT_VERSION {
                    log::info!("layout do HUD feito para o arranjo antigo: posições voltam ao padrão");
                    layout.profiles = Default::default();
                    layout.version = LAYOUT_VERSION;
                }
                layout.active = layout.active.min(1);
                for profile in &mut layout.profiles {
                    for place in profile.places.values_mut() {
                        *place = place.sane();
                    }
                }
                layout
            }
            Err(error) => {
                log::warn!("{}: layout do HUD ilegível ({error}), usando o padrão", path.display());
                HudLayout::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(&HudLayout { version: LAYOUT_VERSION, ..self.clone() }).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    }

    pub fn profile(&self) -> &Profile {
        &self.profiles[self.active.min(1)]
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        &mut self.profiles[self.active.min(1)]
    }

    pub fn place(&self, elem: Elem) -> Place {
        self.profile().get(elem)
    }
}

/// Moves `place` so the part, drawn at `bounds` by default, stays inside `screen`.
pub fn keep_on_screen(elem: Elem, mut place: Place, bounds: Rect, screen: Rect) -> Place {
    let drawn = place.transform(elem, bounds) * bounds;
    let mut shift = Vec2::ZERO;
    if drawn.width() <= screen.width() {
        if drawn.left() < screen.left() {
            shift.x = screen.left() - drawn.left();
        } else if drawn.right() > screen.right() {
            shift.x = screen.right() - drawn.right();
        }
    }
    if drawn.height() <= screen.height() {
        if drawn.top() < screen.top() {
            shift.y = screen.top() - drawn.top();
        } else if drawn.bottom() > screen.bottom() {
            shift.y = screen.bottom() - drawn.bottom();
        }
    }
    place.dx += shift.x;
    place.dy += shift.y;
    place
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, pos2};

    #[test]
    fn scaling_keeps_the_anchored_corner() {
        let bounds = Rect::from_min_size(pos2(700.0, 10.0), vec2(120.0, 120.0));
        let place = Place { scale: 1.5, ..Default::default() };
        let drawn = place.transform(Elem::Radar, bounds) * bounds;
        assert!((drawn.right() - bounds.right()).abs() < 1e-3 && (drawn.top() - bounds.top()).abs() < 1e-3);
        assert!((drawn.width() - 180.0).abs() < 1e-3);
    }

    #[test]
    fn layout_round_trips_and_clamps() {
        let dir = std::env::temp_dir().join(format!("hud_layout_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = HudLayout::path(&dir);
        let mut layout = HudLayout::default();
        layout.active = 1;
        layout.profile_mut().set(Elem::Chat, Place { dx: 30.0, dy: -12.0, scale: 9.0, alpha: 0.6, hidden: false });
        layout.save(&path).unwrap();
        let back = HudLayout::load(&path);
        assert_eq!(back.active, 1);
        assert_eq!(back.place(Elem::Chat), Place { dx: 30.0, dy: -12.0, scale: MAX_SCALE, alpha: 0.6, hidden: false });
        assert_eq!(back.profiles[0].get(Elem::Chat), Place::default());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_part_is_pushed_back_on_screen() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0));
        let bounds = Rect::from_min_size(pos2(8.0, 8.0), vec2(240.0, 96.0));
        let place = keep_on_screen(Elem::Status, Place { dx: -100.0, dy: 500.0, ..Default::default() }, bounds, screen);
        let drawn = place.transform(Elem::Status, bounds) * bounds;
        assert!(screen.contains_rect(drawn), "{drawn:?}");
    }
}
