//! Touch HUD for phones, drawn with egui on top of the world: the player's bars, the target,
//! a radar, menu buttons, a skill bar, chat and the inventory / skills / character / NPC
//! dialog windows. It does not depend on `Interface.xdat`, so it works with clients whose
//! interface the desktop HUD can't read yet (Classic).

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};
use killer_assets::client::DatTables;
use killer_world::chat::ChatLine;
use killer_world::net::NetCommand;
use killer_world::world::{Entity, EntityKind, World};

pub const SKILL_SLOTS: usize = 12;
pub const SHORTCUT_PAGES: i32 = 10;
pub const WHEEL_SLOTS: usize = 10;

use crate::hud_layout::{Elem, HudLayout, Place};

/// What the HUD asks the app to do after the frame.
#[derive(Debug, Clone, PartialEq)]
pub enum HudOut {
    Net(NetCommand),
    /// Acts on an object the way a tap on it in the world would (talk, attack, pick up).
    Act(i32),
    CloseHtml,
    /// "Sair do jogo" in the system menu, after the confirmation.
    Quit,
    /// "Ajuda" in the system menu: the phone's help page in the dialog window.
    ShowHelp,
    /// The shop window closed: forget the list.
    CloseShop,
    /// The teleport window was opened: clear the server's request so it can come again.
    TeleportShown,
    /// The attack / next target / pick up buttons.
    Button(crate::touch_hud::Button),
    /// The padlock: true hides the phone's status and navigation bars (game only).
    Immersive(bool),
    /// Graphics quality chosen in Opções: 0 média, 1 baixa, 2 alta.
    Graphics(u8),
}

/// The camera speeds Opções cycles through, in percent.
pub const CAMERA_SPEEDS: [u16; 6] = [50, 75, 100, 125, 150, 200];

pub fn graphics_label(level: u8) -> &'static str {
    match level {
        1 => "Baixa",
        2 => "Alta",
        _ => "Média",
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Panel {
    #[default]
    None,
    Inventory,
    Skills,
    Character,
    /// The main menu, with the PC client's windows and their hotkeys.
    Menu,
    Actions,
    Quests,
    Clan,
    Map,
    System,
    /// A multisell shop the server opened.
    Shop,
    Buy,
    /// Making, editing and using macros (Alt+R on the PC).
    Macros,
    Options,
    Petition,
    /// What can go on a wheel slot: skills, actions, items and macros, in one window.
    Picker,
    /// The Classic teleport window a gatekeeper opened.
    Teleport,
}

/// The dialog window's "NPC" for the phone's own help page.
pub const HELP_PAGE_ID: i32 = -1;

/// The help page "Ajuda" opens.
pub const HELP_HTML: &str = "<html><body><center><font color=\"LEVEL\">Lineage II no celular</font></center><br>\
Arraste o lado esquerdo da tela para andar e o direito para girar a câmera.<br>\
Toque num NPC ou monstro para selecionar; toque de novo para falar ou atacar.<br>\
O botão da espada ataca o alvo; Pegar apanha itens; Alvo troca de alvo.<br>\
Toque num atalho para usar; segure para tirar. CTRL e SHIFT valem para o próximo uso.<br>\
No chat: //comando para GM, \"nome mensagem para privado.<br>\
Menu do sistema → Opções: editar o HUD e travar a tela cheia (cadeado).<br>\
</body></html>";

/// The character window's tabs, as on the PC client: status, skills, actions, clan, quests.
const HUB_TABS: [(&str, Panel, &str); 5] = [
    ("Status", Panel::Character, "L2UI_CT1.Icon.Icon_DF_MenuWnd_Character"),
    ("Skills", Panel::Skills, "L2UI_CT1.Icon.Icon_DF_MenuWnd_Skill"),
    ("Ações", Panel::Actions, "L2UI_CT1.Icon.Icon_DF_MenuWnd_Action"),
    ("Clã", Panel::Clan, "L2UI_CT1.Icon.Icon_DF_MenuWnd_Clan"),
    ("Missões", Panel::Quests, "L2UI_CT1.Icon.Icon_DF_MenuWnd_Quest"),
];

#[path = "mobile_windows.rs"]
mod windows;
use windows::Picked;

#[derive(Debug)]
pub struct MobileHud {
    panel: Panel,
    page: i32,
    dialog: crate::npc_html::DialogState,
    icons: Option<crate::hud_icons::HudIcons>,
    radar_range: f32,
    chat_open: bool,
    chat_text: String,
    /// The chat line just opened: its text box takes the focus (and the keyboard) once.
    chat_focus: bool,
    chat_focus_tries: u8,
    /// The world was shown since entering: later loads (teleports) stay black, as on the PC.
    pub entered: bool,
    /// The character is in combat stance this frame (no quitting then).
    fighting: bool,
    /// The number pad open for a shop amount: (0 exchange, 1 buy list), the item, digits.
    keypad: Option<(u8, i32, String)>,
    /// A purchase waiting for OK: what it says, and what it sends.
    buy_confirm: Option<(String, NetCommand)>,
    /// Track each finger independently until it ends or is cancelled.
    pub(crate) captured: std::collections::HashSet<u64>,
    pub pending: Vec<HudOut>,
    inv_filter: usize,
    inv_sorted: bool,
    loading_pick: Option<usize>,
    toast_text: Option<(String, f64)>,
    inv_trash: Option<(i32, i32)>,
    ctrl: bool,
    shift: bool,
    chat_tab: usize,
    target_info: bool,
    skill_tab: usize,
    action_tab: usize,
    /// The slot picked in the open window, for the bar under its grid.
    picked: Option<Picked>,
    /// The shop's picked offer, how many, and the list last opened by itself.
    shop_pick: Option<i32>,
    shop_amount: i32,
    shop_seen: Option<(i32, usize)>,
    buy_seen: Option<(i32, usize)>,
    buy_cart: Vec<(i32, i32)>,
    /// Classic auto-hunt as the player wants it: off unless they turn it on here; the server's
    /// saved setting is brought in line at login.
    auto_play: bool,
    /// How much the HUD page is scaled up to the real screen.
    k: f32,
    /// The open tab of the shortcut picker.
    picker_tab: usize,
    /// PvP mode: acting on a player is a forced attack.
    pvp: bool,
    /// The big map: how far it shows from its middle, and how far it was dragged from you.
    map_range: f32,
    map_pan: Vec2,
    /// The big map's size: 0 small, 1 normal, 2 the whole screen.
    map_size: u8,
    /// Which party member the map last centred on, and a short note under its buttons.
    party_pick: usize,
    map_note: Option<String>,
    /// The big map marks the target ("Alvo").
    map_target: bool,
    /// The big map shows where the raid bosses live.
    map_raids: bool,
    /// The wheel slot being held (its index on the page and where it is), with Trocar / Remover.
    slot_menu: Option<(i32, Pos2)>,
    /// A slot whose skill is being swapped: the next skill or item put on the wheel goes there.
    replace_slot: Option<i32>,
    /// The page of `replace_slot` when it isn't the wheel's (the quick bar's).
    replace_page: Option<i32>,
    /// When the auto-hunt setting was last sent and how many times since the player last chose:
    /// the server swallows the first one after login and confirms the others by echoing them.
    auto_play_sent: (f64, u8),
    /// "Tem certeza que quer sair do jogo?" is showing.
    confirm_quit: bool,
    teleport_tab: usize,
    teleport_pick: Option<i32>,
    macro_pick: Option<i32>,
    /// The macro being made or edited.
    macro_edit: Option<l2_net::game::packets::Macro>,
    /// Choosing a skill to add to the macro being edited.
    macro_skill_picker: bool,
    macro_icon_picker: bool,
    petition_text: String,
    /// Where the player put each part, and the file it is saved in (next to the client).
    layout: HudLayout,
    layout_path: Option<std::path::PathBuf>,
    /// The HUD editor, while it is open.
    editor: Option<Editor>,
    /// Each part's default rect last frame, before the layout moves it.
    bounds: std::collections::HashMap<Elem, Rect>,
}

/// The "editar HUD" mode, like the shooters' HUD editors: drag a part to move it, pick it to
/// change its size and transparency, save to one of two profiles.
#[derive(Debug, Clone)]
struct Editor {
    /// The layout as it was saved, for "Sair" without saving.
    saved: HudLayout,
    selected: Option<Elem>,
    collapsed: bool,
    /// "Sair" with unsaved changes asks for a second tap.
    confirm_exit: bool,
    /// When "Salvo" was shown.
    saved_at: Option<f64>,
}

impl Default for MobileHud {
    fn default() -> Self {
        MobileHud {
            panel: Panel::None,
            page: 0,
            dialog: Default::default(),
            icons: None,
            radar_range: 2500.0,
            chat_open: false,
            chat_text: String::new(),
            chat_focus: false,
            chat_focus_tries: 0,
            entered: false,
            fighting: false,
            keypad: None,
            buy_confirm: None,
            captured: Default::default(),
            pending: Vec::new(),
            inv_filter: 0,
            inv_sorted: true,
            loading_pick: None,
            toast_text: None,
            inv_trash: None,
            ctrl: false,
            shift: false,
            chat_tab: 0,
            target_info: false,
            skill_tab: 0,
            action_tab: 0,
            picked: None,
            shop_pick: None,
            shop_amount: 1,
            shop_seen: None,
            buy_seen: None,
            buy_cart: Vec::new(),
            auto_play: false,
            k: 1.0,
            picker_tab: 0,
            pvp: false,
            map_range: 30_000.0,
            map_pan: Vec2::ZERO,
            map_size: 1,
            party_pick: 0,
            map_note: None,
            map_target: false,
            map_raids: false,
            slot_menu: None,
            replace_slot: None,
            replace_page: None,
            auto_play_sent: (f64::NEG_INFINITY, 0),
            confirm_quit: false,
            teleport_tab: 0,
            teleport_pick: None,
            macro_pick: None,
            macro_edit: None,
            macro_skill_picker: false,
            macro_icon_picker: false,
            petition_text: String::new(),
            layout: HudLayout::default(),
            layout_path: None,
            editor: None,
            bounds: Default::default(),
        }
    }
}

pub struct MobileView<'a> {
    pub world: &'a World,
    pub tables: Option<&'a DatTables>,
    pub chat: Vec<&'a ChatLine>,
    pub client_root: &'a std::path::Path,
    /// Where each nearby creature's head and feet are on screen, for its name and the
    /// selection ring.
    pub anchors: Vec<Anchor>,
}

/// A creature on screen: over its head, and the ring around its feet (only for the target).
#[derive(Debug, Clone)]
pub struct Anchor {
    pub object_id: i32,
    pub head: Pos2,
    /// Where its feet are on screen: with `head`, the body a finger can be over.
    pub feet: Pos2,
    pub ring: Vec<Pos2>,
}

const PANEL: Color32 = Color32::from_rgba_premultiplied(12, 14, 20, 200);
const EDGE: Color32 = Color32::from_rgba_premultiplied(150, 130, 90, 220);
const GOLD: Color32 = Color32::from_rgb(232, 205, 140);
const CP: Color32 = Color32::from_rgb(214, 150, 40);
const HP: Color32 = Color32::from_rgb(190, 40, 40);
const MP: Color32 = Color32::from_rgb(40, 90, 200);

impl MobileHud {
    /// Decides whether a touch belongs to the HUD: one that starts over an egui area is the
    /// HUD's until it lifts.
    pub fn captures(&mut self, ctx: &egui::Context, touch: &winit::event::Touch) -> bool {
        use winit::event::TouchPhase;
        if self.editor.is_some() {
            self.captured.clear();
            // While editing, every touch is the editor's: nothing moves the character.
            return true;
        }
        let ppp = f64::from(ctx.pixels_per_point().max(0.01));
        let pos = pos2((touch.location.x / ppp) as f32, (touch.location.y / ppp) as f32);
        match touch.phase {
            TouchPhase::Started => {
                let over = self.covers(ctx, pos);
                if over {
                    self.captured.insert(touch.id);
                }
                over
            }
            TouchPhase::Moved => self.captured.contains(&touch.id),
            TouchPhase::Ended | TouchPhase::Cancelled => self.captured.remove(&touch.id),
        }
    }

    /// Whether walking by tapping the ground is switched off (joystick only).
    pub fn tap_move_off(&self) -> bool {
        self.layout.walk_mode == 1
    }

    /// Whether the joystick is switched off (walking by tapping only).
    pub fn joystick_off(&self) -> bool {
        self.layout.walk_mode == 2
    }

    /// The pages the auto-hunt uses (page 1 when none is set).
    pub(super) fn auto_pages(&self) -> u16 {
        if self.layout.auto_pages == 0 { 1 } else { self.layout.auto_pages }
    }

    /// Tells the server which shortcuts the auto-hunt uses: every skill the wheel shows on the
    /// chosen pages, in slot order, when `on`. Every other skill shortcut is switched off first,
    /// so nothing the wheel hides (the server's default Self Heal sits in slot 11) or that an
    /// earlier session left on keeps being cast.
    pub(super) fn send_auto_shortcuts(&mut self, view: &MobileView, on: bool) {
        if l2_dat::classic_protocol().is_none() {
            return;
        }
        let pages = self.auto_pages();
        let mut slots: Vec<(i32, bool)> = view
            .world
            .shortcuts
            .iter()
            .filter(|s| matches!(s.kind, ShortcutKind::Skill { .. }))
            .map(|s| {
                let chosen = on && pages & (1 << (s.slot / 12)) != 0 && ((s.slot % 12) as usize) < WHEEL_SLOTS;
                (s.slot, chosen)
            })
            .collect();
        slots.sort_unstable_by_key(|&(slot, chosen)| (chosen, slot));
        for (slot, chosen) in slots {
            self.pending.push(HudOut::Net(NetCommand::ActivateAutoShortcut { slot: slot as i16, active: chosen }));
        }
    }

    /// A line at the top of the screen for a few seconds.
    fn toast(&mut self, ctx: &egui::Context, text: &str) {
        self.toast_text = Some((text.to_string(), ctx.input(|i| i.time)));
    }

    fn draw_toast(&mut self, ctx: &egui::Context, page: Rect) {
        let Some((text, at)) = self.toast_text.clone() else { return };
        let age = ctx.input(|i| i.time) - at;
        if age > 3.5 {
            self.toast_text = None;
            return;
        }
        let alpha = ((3.5 - age) / 0.5).clamp(0.0, 1.0) as f32;
        egui::Area::new(egui::Id::new("m_toast")).fixed_pos(pos2(page.center().x - 180.0, page.top() + 58.0)).order(egui::Order::Middle).interactable(false).show(ctx, |ui| {
            ui.multiply_opacity(alpha);
            egui::Frame::new().fill(Color32::from_rgba_unmultiplied(10, 12, 18, 225)).stroke(Stroke::new(1.0, GOLD)).corner_radius(CornerRadius::same(5)).inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                ui.set_max_width(340.0);
                ui.label(egui::RichText::new(text).size(11.0).color(Color32::WHITE));
            });
        });
        ctx.set_transform_layer(egui::LayerId::new(egui::Order::Middle, egui::Id::new("m_toast")), egui::emath::TSTransform::from_scaling(self.k));
        ctx.request_repaint();
    }

    pub fn wants_keyboard(&self) -> bool {
        self.chat_open || self.macro_edit.is_some() || self.panel == Panel::Petition
    }

    fn covers(&self, ctx: &egui::Context, pos: Pos2) -> bool {
        ctx.layer_id_at(pos).is_some_and(|layer| layer.order != egui::Order::Background)
    }

    pub fn paint(&mut self, ctx: &egui::Context, view: &MobileView) {
        self.entered = true;
        self.fighting = in_battle(view.world);
        self.icons.get_or_insert_with(|| crate::hud_icons::HudIcons::new(view.client_root.to_path_buf())).poll(ctx);
        self.loading_pick = None;
        let screen = ctx.content_rect();
        if self.layout_path.is_none() {
            let path = HudLayout::path(view.client_root);
            self.layout = HudLayout::load(&path);
            self.layout_path = Some(path);
        }
        // The HUD is laid out on a phone-sized page (393 points high) and drawn scaled up to
        // the real screen, so it keeps its proportions whatever the phone's resolution.
        self.k = (screen.height() / HUD_HEIGHT).clamp(1.0, 6.0);
        let page = Rect::from_min_size(screen.min, screen.size() / self.k);
        self.apply_layout(ctx);
        self.name_tags(ctx, view);
        self.status_panel(ctx, view);
        self.buffs(ctx, view);
        self.target_panel(ctx, view, page);
        self.radar(ctx, view, page);
        self.menu_buttons(ctx, view, page);
        self.skill_wheel(ctx, view, page);
        self.action_row(ctx, view, page);
        self.quick_bar(ctx, view, page);
        self.chat_box(ctx, view, page);
        self.system_messages(ctx, view, page);
        self.cast_bar(ctx, view, page);
        self.record_bounds(ctx);
        self.draw_toast(ctx, page);
        self.death_window(ctx, view, page);
        self.quit_confirmation(ctx, page);
        self.shop_keypad(ctx, page);
        self.buy_confirmation(ctx, page);
        self.slot_menu_popup(ctx, page);
        if self.editor.is_some() {
            self.edit_overlay(ctx, page);
            self.editor_panel(ctx, page);
            return;
        }
        let shop = view.world.windows.multisell.as_ref().map(|s| (s.list_id, s.offers.len()));
        if shop.is_some_and(|(list, _)| self.shop_seen.is_none_or(|(seen, _)| seen != list)) {
            self.panel = Panel::Shop;
            self.shop_pick = None;
            self.pending.push(HudOut::CloseHtml);
            self.shop_amount = 1;
        }
        self.shop_seen = shop;
        let buy = view.world.windows.buy.as_ref().map(|s| (s.list_id, s.items.len()));
        if buy.is_some() && buy != self.buy_seen {
            self.panel = Panel::Buy;
            self.shop_pick = None;
            self.pending.push(HudOut::CloseHtml);
            self.shop_amount = 1;
        }
        self.buy_seen = buy;
        let now = ctx.input(|i| i.time);
        if let Some(setting) = view.world.auto_play
            && setting.active != self.auto_play
            && now - self.auto_play_sent.0 >= 1.0
            && self.auto_play_sent.1 < 6
        {
            self.auto_play_sent = (now, self.auto_play_sent.1 + 1);
            self.pending.push(HudOut::Net(NetCommand::AutoPlay(l2_net::game::classic_world::AutoPlaySetting { active: self.auto_play, ..setting })));
        }
        let hub = HUB_TABS.iter().position(|t| t.1 == self.panel);
        match hub {
            Some(tab) => {
                let icons: Vec<Option<egui::TextureId>> = HUB_TABS.iter().map(|t| self.icon(Some(t.2.to_string()))).collect();
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::new("m_hub"), tab);
                    d.insert_temp(egui::Id::new("m_hub_icons"), icons);
                });
            }
            None => ctx.data_mut(|d| d.remove::<usize>(egui::Id::new("m_hub"))),
        }
        // Windows are laid out on a page too (a phone at one point per pixel would draw them
        // tiny) and scaled up by their own factor.
        let kw = (screen.height() / WINDOW_PAGE_H).clamp(1.0, 6.0);
        let screen = Rect::from_min_size(screen.min, screen.size() / kw);
        if view.world.windows.teleport_ui {
            self.panel = Panel::Teleport;
            self.teleport_pick = None;
            self.pending.push(HudOut::TeleportShown);
            self.pending.push(HudOut::CloseHtml);
        }
        match self.panel {
            Panel::Inventory => self.inventory_window(ctx, view, screen),
            Panel::Skills => self.skills_window(ctx, view, screen),
            Panel::Character => self.character_window(ctx, view, screen),
            Panel::Menu => self.main_menu_window(ctx, screen),
            Panel::Actions => self.actions_window(ctx, view, screen),
            Panel::Quests => self.quests_window(ctx, view, screen),
            Panel::Clan => self.clan_window(ctx, view, screen),
            Panel::Map => self.map_window(ctx, view, screen),
            Panel::System => self.system_window(ctx, screen),
            Panel::Shop => self.multisell_window(ctx, view, screen),
            Panel::Buy => self.buy_window(ctx, view, screen),
            Panel::Macros => self.macros_window(ctx, view, screen),
            Panel::Options => self.options_window(ctx, screen),
            Panel::Petition => self.petition_window(ctx, screen),
            Panel::Teleport => self.teleport_window(ctx, view, screen),
            Panel::Picker => self.picker_window(ctx, view, screen),
            Panel::None => {}
        }
        if self.target_info {
            self.target_info_window(ctx, view, screen);
        }
        if let Some(tab) = ctx.data_mut(|d| d.remove_temp::<usize>(egui::Id::new("m_hub_click"))) {
            if self.panel != Panel::None {
                self.open_panel(HUB_TABS[tab].1);
            }
        }
        self.html_window(ctx, view, screen);
        let zoom = egui::emath::TSTransform::from_scaling(kw);
        let layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Foreground || l.order == egui::Order::Tooltip).collect());
        for layer in layers {
            let own = ["m_chat_input", "m_death", "m_slot_menu", "m_quit", "m_editor", "m_keypad", "m_buyconfirm"].iter().any(|name| layer.id == egui::Id::new(*name))
                || Elem::all().iter().any(|e| layer.id == egui::Id::new(("m_edit", e.key().as_str())));
            if !own {
                ctx.set_transform_layer(layer, zoom);
            }
        }
    }

    /// The PC-phone status box: level and name on top, thin CP / HP / MP / EXP bars.
    fn status_panel(&mut self, ctx: &egui::Context, view: &MobileView) {
        let Some(me) = view.world.me.as_ref() else { return };
        let alpha_status = self.layout.place(Elem::Status).alpha;
        egui::Area::new(egui::Id::new("m_status")).fixed_pos(pos2(4.0, 4.0)).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha_status);
            let (rect, response) = ui.allocate_exact_size(vec2(STATUS_W, STATUS_H), Sense::click());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgba_premultiplied(8, 10, 16, 200));
            p.rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.0, Color32::from_rgba_premultiplied(120, 110, 90, 200)), egui::StrokeKind::Inside);
            let inner = rect.shrink2(vec2(4.0, 3.0));
            // The level in its little box, then the name.
            let level = Rect::from_min_size(inner.min, vec2(20.0, 13.0));
            p.rect_filled(level, CornerRadius::same(2), Color32::from_rgba_premultiplied(40, 40, 46, 230));
            p.text(level.center(), Align2::CENTER_CENTER, me.level.to_string(), FontId::proportional(9.5), Color32::from_gray(225));
            p.text(pos2(level.right() + 5.0, level.center().y), Align2::LEFT_CENTER, short(&me.name, 20), FontId::proportional(10.5), Color32::from_rgb(245, 240, 225));
            let exp = view.world.user_extras.as_ref().map_or(0.0, |extras| extras.exp_percent);
            let exp = if exp > 1.0 { exp / 100.0 } else { exp };
            let rows: [(&str, Option<(i32, i32)>, Color32); 3] = [("CP", me.cp, CP), ("HP", me.hp, HP), ("MP", me.mp, MP)];
            let bar_h = 11.0;
            for (i, (label, value, color)) in rows.into_iter().enumerate() {
                let bar = Rect::from_min_size(pos2(inner.left(), inner.top() + 16.0 + i as f32 * (bar_h + 2.0)), vec2(inner.width(), bar_h));
                draw_bar(p, bar, value, color, "");
                let text = value.map_or(label.to_string(), |(cur, max)| format!("{label}   {cur}/{max}"));
                outlined_text(p, bar.center(), Align2::CENTER_CENTER, &text, 8.5);
            }
            let bar = Rect::from_min_size(pos2(inner.left(), inner.top() + 16.0 + 3.0 * (bar_h + 2.0)), vec2(inner.width(), bar_h - 2.0));
            p.rect_filled(bar, CornerRadius::same(1), Color32::from_gray(26));
            p.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * exp.clamp(0.0, 1.0), bar.height())), CornerRadius::same(1), Color32::from_rgb(150, 120, 200));
            outlined_text(p, bar.center(), Align2::CENTER_CENTER, &format!("{:.3}%", exp * 100.0), 8.0);
            // As on the PC, tapping your own name targets yourself (to buff yourself); the
            // character window is the "Personagem" button.
            if response.clicked() {
                self.pending.push(HudOut::Act(me.object_id));
            }
        });
    }

    fn target_panel(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let target = view.world.target.and_then(|id| view.world.entity(id).map(|e| (id, e)));
        let Some((id, target)) = target else {
            if self.editor.is_some() {
                let pos = pos2(screen.center().x - 110.0, 4.0);
                self.placeholder(ctx, "m_target", Elem::Target, Rect::from_min_size(pos, vec2(220.0, 44.0)));
            }
            return;
        };
        let width = 220.0;
        let height = 44.0;
        let pos = pos2(screen.center().x - width / 2.0, 4.0);
        let alpha_target = self.layout.place(Elem::Target).alpha;
        egui::Area::new(egui::Id::new("m_target")).fixed_pos(pos).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha_target);
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(3), Color32::from_rgba_premultiplied(8, 10, 16, 200));
            ui.painter().rect_stroke(rect, CornerRadius::same(3), Stroke::new(1.0, Color32::from_rgba_premultiplied(120, 110, 90, 200)), egui::StrokeKind::Inside);
            let button = 28.0;
            let close = Rect::from_min_size(pos2(rect.right() - 6.0 - button, rect.top() + 8.0), vec2(button, button));
            let info = close.translate(vec2(-button - 4.0, 0.0));
            let body = Rect::from_min_max(rect.min + vec2(8.0, 5.0), pos2(info.left() - 6.0, rect.bottom() - 5.0));
            let p = ui.painter();
            let name = entity_name(target, view.tables);
            let color = match (&target.kind, view.world.target_color) {
                (EntityKind::Npc { attackable: true, .. }, Some(difference)) => level_color(difference),
                _ => name_color(target),
            };
            p.text(pos2(body.center().x, body.top()), Align2::CENTER_TOP, short(&name, 24), FontId::proportional(11.5), color);
            let bar = Rect::from_min_size(pos2(body.left(), body.top() + 18.0), vec2(body.width(), 11.0));
            draw_bar(p, bar, target.hp, HP, "");
            let percent = target.hp.filter(|(_, max)| *max > 0).map(|(cur, max)| cur as f32 / max as f32 * 100.0);
            p.text(bar.center(), Align2::CENTER_CENTER, percent.map_or("—".to_string(), |f| format!("{f:.0}%")), FontId::proportional(10.0), Color32::WHITE);
            if square_button(ui, info, Glyph::Info, self.target_info, egui::Id::new("m_target_info")).clicked() {
                self.target_info = !self.target_info;
            }
            if square_button(ui, close, Glyph::Close, false, egui::Id::new("m_target_close")).clicked() {
                self.pending.push(HudOut::Net(NetCommand::TargetCancel));
            }
            // The panel itself does nothing on a tap, so the × or a stray touch can't start an
            // attack; attacking is the sword's job.
            let _ = (body, id);
        });
    }

    /// The round minimap in the top-right corner, its zoom buttons on its left.
    fn radar(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(me) = view.world.me.as_ref() else { return };
        let r = MAP_R;
        let center = radar_center(screen);
        let pos = center - vec2(r + 22.0, r + 4.0);
        let alpha_radar = self.layout.place(Elem::Radar).alpha;
        egui::Area::new(egui::Id::new("m_radar")).fixed_pos(pos).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha_radar);
            let (rect, _) = ui.allocate_exact_size(vec2(2.0 * r + 26.0, 2.0 * r + 20.0), Sense::hover());
            let c = pos2(rect.right() - r - 4.0, rect.top() + r + 4.0);
            let p = ui.painter();
            p.circle_filled(c, r, Color32::from_rgba_premultiplied(16, 26, 22, 230));
            // The client's world map inside the circle, as the PC's minimap.
            self.paint_world_map_circle(p, c, r - 2.0, vec2(me.position.x, me.position.y), (r - 2.0) / self.radar_range);
            for entity in view.world.entities.values() {
                if entity.object_id == me.object_id {
                    continue;
                }
                let d = vec2(entity.position.x - me.position.x, entity.position.y - me.position.y) / self.radar_range * (r - 2.0);
                if d.length() > r - 4.0 {
                    continue;
                }
                let color = match &entity.kind {
                    EntityKind::Npc { attackable: true, .. } => Color32::from_rgb(235, 80, 65),
                    EntityKind::Npc { .. } => Color32::from_rgb(110, 225, 120),
                    EntityKind::Player { .. } => Color32::from_rgb(110, 170, 255),
                    EntityKind::Item { .. } => Color32::from_rgb(245, 220, 90),
                };
                let dot = if view.world.target == Some(entity.object_id) { 3.5 } else { 2.0 };
                p.circle_filled(c + d, dot, color);
            }
            // You: an arrow pointing where you face.
            let angle = me.heading as f32 / 65536.0 * std::f32::consts::TAU;
            let (dir, side) = (vec2(angle.cos(), angle.sin()), vec2(-angle.sin(), angle.cos()));
            let arrow = vec![c + dir * 6.0, c - dir * 4.0 + side * 4.0, c - dir * 2.0, c - dir * 4.0 - side * 4.0];
            p.add(egui::Shape::convex_polygon(arrow, Color32::WHITE, Stroke::new(1.0, Color32::BLACK)));
            // The ring, with the compass mark.
            p.circle_stroke(c, r, Stroke::new(3.0, Color32::from_rgb(60, 66, 80)));
            p.circle_stroke(c, r + 1.5, Stroke::new(1.0, Color32::from_rgb(150, 160, 180)));
            p.text(c + vec2(r * 0.72, -r * 0.72), Align2::CENTER_CENTER, "N", FontId::proportional(9.0), Color32::from_rgb(235, 70, 60));
            let coords = format!("{:.0}, {:.0}", me.position.x, me.position.y);
            outlined_text(p, pos2(c.x, c.y + r + 9.0), Align2::CENTER_CENTER, &coords, 8.5);
            let (pvp, pk) = (view.world.social.pvp_kills, view.world.social.pk_kills);
            if pvp > 0 || pk > 0 {
                let line = format!("PvP {pvp}  ·  PK {pk}");
                let at = pos2(c.x, c.y + r + 20.0);
                for d in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] {
                    p.text(at + d, Align2::CENTER_CENTER, &line, FontId::proportional(8.5), Color32::BLACK);
                }
                p.text(at, Align2::CENTER_CENTER, line, FontId::proportional(8.5), if pk > 0 { Color32::from_rgb(255, 110, 90) } else { Color32::from_rgb(200, 150, 255) });
            }
            for (glyph, at, id) in [(Glyph::Plus, c + vec2(-r * 0.78, -r * 0.74), "m_zoom_in"), (Glyph::Minus, c + vec2(-r * 0.78, r * 0.74), "m_zoom_out")] {
                let button = Rect::from_center_size(at, vec2(18.0, 18.0));
                let response = ui.interact(button, egui::Id::new(id), Sense::click());
                let p = ui.painter();
                p.circle_filled(at, 9.0, if response.is_pointer_button_down_on() { Color32::from_gray(90) } else { Color32::from_rgb(28, 30, 38) });
                p.circle_stroke(at, 9.0, Stroke::new(1.0, Color32::from_gray(200)));
                draw_glyph(p, glyph, at, 5.0, Color32::WHITE);
                if response.clicked() {
                    self.radar_range = if glyph == Glyph::Plus { (self.radar_range / 1.6).max(500.0) } else { (self.radar_range * 1.6).min(12000.0) };
                }
            }
        });
    }

    /// The menu icons in a row left of the minimap, the adena under them.
    fn menu_buttons(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let entries = [
            (Glyph::Person, Panel::Character, "L2UI_CT1.Icon.Icon_DF_MenuWnd_Character"),
            (Glyph::Bag, Panel::Inventory, "L2UI_CT1.Icon.Icon_DF_MenuWnd_Inventory"),
            (Glyph::Book, Panel::Skills, "L2UI_CT1.Icon.Icon_DF_MenuWnd_Skill"),
            (Glyph::Menu, Panel::Menu, "L2UI_CT1.Icon.Icon_DF_MenuWnd_SystemMenu"),
        ];
        let textures: Vec<Option<egui::TextureId>> = entries.iter().map(|e| self.icon(Some(e.2.to_string()))).collect();
        let (size, gap) = (29.0, 4.0);
        let width = 4.0 * size + 3.0 * gap;
        let right = radar_center(screen).x - MAP_R - 28.0;
        let adena = view.world.inventory.items.iter().find(|i| i.item_id == 57).map_or(0, |i| i.count);
        let alpha_menu = self.layout.place(Elem::Menu).alpha;
        egui::Area::new(egui::Id::new("m_menu")).fixed_pos(pos2(right - width, 3.0)).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha_menu);
            let (area, _) = ui.allocate_exact_size(vec2(width, size + 16.0), Sense::hover());
            for (i, (glyph, panel, _)) in entries.into_iter().enumerate() {
                let rect = Rect::from_min_size(area.min + vec2(i as f32 * (size + gap), 0.0), vec2(size, size));
                let response = ui.interact(rect, egui::Id::new(("m_menu", i)), Sense::click());
                let p = ui.painter();
                let active = self.panel == panel || response.is_pointer_button_down_on();
                p.rect(rect, CornerRadius::same(3), Color32::from_rgba_premultiplied(10, 12, 18, 210), Stroke::new(1.0, if active { GOLD } else { Color32::from_rgba_premultiplied(110, 110, 120, 200) }), egui::StrokeKind::Inside);
                match textures[i] {
                    Some(texture) => {
                        let tint = if active { Color32::from_gray(200) } else { Color32::WHITE };
                        p.image(texture, rect.shrink(1.5), Rect::from_min_max(pos2(0.0, 0.0), pos2(MENU_ICON_UV, MENU_ICON_UV)), tint);
                    }
                    None => draw_glyph(p, glyph, rect.center(), 9.0, GOLD),
                }
                if response.clicked() {
                    self.toggle(panel);
                }
            }
            outlined_text(ui.painter(), pos2(area.right(), area.top() + size + 8.0), Align2::RIGHT_CENTER, &group_thousands(adena), 9.5);
        });
    }

    /// The shortcut slots of the shown page in two arcs around the attack button, as on the
    /// phone clients: tap to use, hold to remove.
    fn skill_wheel(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let center = wheel_center(screen);
        let shortcuts = page_shortcuts(view.world, self.page);
        // An empty shortcut list is valid after removing the last slot.
        for (index, slot_center) in wheel_slots(center).into_iter().enumerate() {
            let content = shortcuts.get(&(index as i32)).copied();
            let rect = Rect::from_center_size(slot_center, vec2(SLOT_R * 2.0, SLOT_R * 2.0));
            let alpha_skills = self.layout.place(Elem::Slot(index as u8)).alpha;
            egui::Area::new(egui::Id::new(("m_slot", index))).fixed_pos(rect.min).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha_skills);
                let (rect, response) = ui.allocate_exact_size(rect.size(), Sense::click());
                let pressed = response.is_pointer_button_down_on();
                let c = rect.center();
                let icon = content.and_then(|shortcut| self.shortcut_icon(view, shortcut.kind));
                let p = ui.painter();
                p.circle_filled(c, SLOT_R, Color32::from_rgba_premultiplied(10, 10, 14, 210));
                match (content, icon) {
                    (Some(_), Some(texture)) => {
                        let tint = if pressed { Color32::from_gray(140) } else { Color32::WHITE };
                        let mut mesh = egui::Mesh::with_texture(texture);
                        add_disc(&mut mesh, c, SLOT_R - 2.0, tint);
                        p.add(mesh);
                    }
                    (Some(shortcut), None) => {
                        let (label, color) = shortcut_label(view, shortcut.kind);
                        p.text(c, Align2::CENTER_CENTER, wrap_label(&label, 6, 2), FontId::proportional(7.0), color);
                    }
                    (None, _) => {
                        p.text(c, Align2::CENTER_CENTER, "+", FontId::proportional(12.0), Color32::from_gray(95));
                    }
                }
                p.circle_stroke(c, SLOT_R - 0.5, Stroke::new(if pressed { 2.0 } else { 1.0 }, if pressed { Color32::WHITE } else { Color32::from_rgba_premultiplied(170, 170, 180, 220) }));
                if content.is_some_and(|s| Self::shortcut_active(view, s.kind)) {
                    // On: a pulsing gold ring, as the PC lights an active shot or toggle.
                    active_shine(p, Rect::from_center_size(c, vec2(SLOT_R * 2.0, SLOT_R * 2.0)), ui.ctx().input(|i| i.time), true);
                    ui.ctx().request_repaint();
                }
                // The slot's number beside it, as the phone clients show.
                outlined_text(p, c + vec2(-SLOT_R * 0.9, -SLOT_R * 0.9), Align2::CENTER_CENTER, &(index + 1).to_string(), 8.5);
                if let Some(ShortcutKind::Item { object_id }) = content.map(|s| s.kind)
                    && let Some(item) = view.world.inventory.items.iter().find(|i| i.object_id == object_id).filter(|i| i.count > 1)
                {
                    outlined_text(p, pos2(c.x, rect.bottom() - 1.0), Align2::CENTER_BOTTOM, &compact_count(item.count), 8.0);
                }
                // Recharging: a dark sweep over the icon and the seconds left, better than the
                // PC's plain grey.
                if let Some(ShortcutKind::Skill { skill_id, .. }) = content.map(|s| s.kind)
                    && let Some((cast, reuse)) = view.world.my_reuse.get(&skill_id)
                {
                    let left = *reuse as f32 / 1000.0 - cast.elapsed().as_secs_f32();
                    if left > 0.0 {
                        let fraction = (left / (*reuse as f32 / 1000.0)).clamp(0.0, 1.0);
                        let steps = (fraction * 40.0).ceil() as usize;
                        let mut points = vec![c];
                        for i in 0..=steps {
                            let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 40.0 * std::f32::consts::TAU;
                            points.push(c + vec2(a.cos(), a.sin()) * (SLOT_R - 1.0));
                        }
                        let mut mesh = egui::Mesh::default();
                        for point in &points {
                            mesh.colored_vertex(*point, Color32::from_black_alpha(160));
                        }
                        for i in 1..points.len() as u32 - 1 {
                            mesh.add_triangle(0, i, i + 1);
                        }
                        p.add(mesh);
                        let text = if left >= 10.0 { format!("{left:.0}") } else { format!("{left:.1}") };
                        outlined_text(p, c, Align2::CENTER_CENTER, &text, 10.0);
                        ui.ctx().request_repaint();
                    }
                }
                // A macro shows its short name over its icon, as on the PC.
                if let Some(ShortcutKind::Macro { id }) = content.map(|s| s.kind)
                    && let Some(m) = view.world.macros.macros.iter().find(|m| m.id == id)
                {
                    outlined_text(p, c, Align2::CENTER_CENTER, &m.acronym, 9.0);
                }
                match content {
                    Some(shortcut) => {
                        if response.clicked() {
                            match (shortcut.kind, self.shortcut_net(view, shortcut.kind)) {
                                (ShortcutKind::Action { id }, _) => self.use_action(view, id),
                                (_, Some(command)) => self.pending.push(HudOut::Net(command)),
                                (ShortcutKind::Macro { id }, None) => self.run_macro(view, id),
                                _ => {}
                            }
                        }
                        // Holding a slot asks what to do with it: swap it for another or empty it.
                        if response.long_touched() || response.secondary_clicked() {
                            self.slot_menu = Some((index as i32, c));
                        }
                    }
                    None => {
                        // An empty slot: choose what goes exactly there.
                        if response.clicked() {
                            self.replace_slot = Some(index as i32);
                            self.panel = Panel::Picker;
                        }
                    }
                }
            });
        }
        // The attack button, big and red, at the centre of the arcs.
        let rect = Rect::from_center_size(center, vec2(ATTACK_R * 2.0, ATTACK_R * 2.0));
        let alpha_attack = self.layout.place(Elem::Attack).alpha;
        let sword = self.icon(Some(ATTACK_ICON.to_string()));
        egui::Area::new(egui::Id::new("m_attack")).fixed_pos(rect.min).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha_attack);
            let (rect, response) = ui.allocate_exact_size(rect.size(), Sense::click());
            let pressed = response.is_pointer_button_down_on();
            let p = ui.painter();
            let c = rect.center();
            // The Actions window's sword (Alt+C), round, in a gold ring.
            p.circle_filled(c, ATTACK_R, Color32::from_rgb(12, 18, 28));
            match sword {
                Some(texture) => {
                    let tint = if pressed { Color32::from_gray(150) } else { Color32::WHITE };
                    let mut mesh = egui::Mesh::with_texture(texture);
                    add_disc(&mut mesh, c, ATTACK_R - 3.0, tint);
                    p.add(mesh);
                }
                None => {
                    p.circle_filled(c, ATTACK_R - 4.0, if pressed { Color32::from_rgb(150, 30, 25) } else { Color32::from_rgb(185, 42, 34) });
                    p.text(c, Align2::CENTER_CENTER, "Atacar", FontId::proportional(16.0), Color32::WHITE);
                }
            }
            p.circle_stroke(c, ATTACK_R - 1.5, Stroke::new(3.0, if pressed { Color32::WHITE } else { Color32::from_rgb(70, 78, 96) }));
            p.circle_stroke(c, ATTACK_R - 0.5, Stroke::new(1.0, Color32::from_rgb(70, 52, 24)));
            if response.clicked() {
                self.pending.push(HudOut::Button(crate::touch_hud::Button::Attack));
            }
        });
    }

    /// The round buttons around the attack button, as the phone clients have them: AUTO, CTRL,
    /// SHIFT, next target, pick up, PvP and the padlock, and the arc of numbered shortcut pages.
    fn action_row(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let center = wheel_center(screen);
        let alpha = self.layout.place(Elem::Actions).alpha;
        let pickup = self.icon(Some(PICKUP_ICON.to_string()));
        let target = self.icon(Some(TARGET_ICON.to_string()));
        let locked = !self.layout.show_system_bars;
        // (id, offset from the attack button, radius, label or icon, lit)
        let buttons: [(&str, Vec2, f32, RoundFace, bool); 7] = [
            ("m_actions", vec2(-58.0, 0.0), 22.0, RoundFace::Text("AUTO"), self.auto_play),
            ("m_act_ctrl", vec2(5.0, -53.0), 15.0, RoundFace::Text("CTRL"), self.ctrl),
            ("m_act_shift", vec2(-34.0, -43.0), 15.0, RoundFace::Text("SHIFT"), self.shift),
            ("m_act_target", vec2(-169.0, -2.0), 16.0, RoundFace::Icon(target), false),
            ("m_act_pickup", vec2(-166.0, -40.0), 16.0, RoundFace::Icon(pickup), false),
            ("m_act_pvp", vec2(-203.0, -2.0), 13.0, RoundFace::Text("PvP"), self.pvp),
            ("m_act_lock", vec2(-200.0, -38.0), 13.0, RoundFace::Glyph(if locked { Glyph::LockClosed } else { Glyph::LockOpen }), locked),
        ];
        for (id, offset, r, face, lit) in buttons {
            let rect = Rect::from_center_size(center + offset, vec2(2.0 * r, 2.0 * r));
            let clicked = egui::Area::new(egui::Id::new(id))
                .fixed_pos(rect.min)
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    ui.multiply_opacity(alpha);
                    let (rect, response) = ui.allocate_exact_size(rect.size(), Sense::click());
                    round_button(ui.painter(), rect.center(), r, face, lit, response.is_pointer_button_down_on());
                    response.clicked()
                })
                .inner;
            if clicked {
                match id {
                    "m_actions" => {
                        // Classic's auto-hunt: the server picks targets and fights while it is on.
                        self.auto_play = !self.auto_play;
                        self.auto_play_sent = (f64::NEG_INFINITY, 0);
                        self.send_auto_shortcuts(view, self.auto_play);
                        self.toast(ctx, if self.auto_play { "Auto LIGADO: o servidor caça os monstros por perto (não ataca em cidade/zona de paz)" } else { "Auto desligado" });
                    }
                    "m_act_ctrl" => self.ctrl = !self.ctrl,
                    "m_act_shift" => self.shift = !self.shift,
                    "m_act_target" => self.pending.push(HudOut::Button(crate::touch_hud::Button::Target)),
                    "m_act_pickup" => self.pending.push(HudOut::Button(crate::touch_hud::Button::Pickup)),
                    // PvP: a tap on a player attacks, as Ctrl+click on the PC, without holding CTRL.
                    "m_act_pvp" => {
                        self.pvp = !self.pvp;
                        self.toast(ctx, if self.pvp { "PvP LIGADO: tocar num jogador, o botão de ataque e as skills atacam jogadores" } else { "PvP desligado: jogadores não são atacados" });
                    }
                    _ => self.toggle_lock(),
                }
            }
        }
        // The pages, numbered, along an arc outside the slots; the shown one is gold.
        for page in 0..SHORTCUT_PAGES {
            let a = (90.0 + 7.0 * page as f32).to_radians();
            let at = center + vec2(a.cos() * PAGE_ARC, -a.sin() * PAGE_ARC);
            let rect = Rect::from_center_size(at, vec2(18.0, 18.0));
            let clicked = egui::Area::new(egui::Id::new(("m_page", page)))
                .fixed_pos(rect.min)
                .order(egui::Order::Middle)
                .show(ctx, |ui| {
                    ui.multiply_opacity(alpha);
                    let (rect, response) = ui.allocate_exact_size(rect.size(), Sense::click());
                    let p = ui.painter();
                    let c = rect.center();
                    let shown = self.page == page;
                    p.circle_filled(c, 9.0, if shown { Color32::from_rgb(200, 160, 60) } else { Color32::from_rgba_premultiplied(30, 32, 40, 220) });
                    p.circle_stroke(c, 9.0, Stroke::new(1.0, if shown { Color32::from_rgb(255, 230, 150) } else { Color32::from_gray(150) }));
                    p.text(c, Align2::CENTER_CENTER, (page + 1).to_string(), FontId::proportional(9.0), if shown { Color32::BLACK } else { Color32::from_gray(220) });
                    response.clicked()
                })
                .inner;
            if clicked {
                self.page = page;
            }
        }
    }

    /// The small two-row bar at the bottom centre, for potions and other items: the last
    /// shortcut page's twelve slots.
    fn quick_bar(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        const SIZE: f32 = 18.0;
        const GAP: f32 = 2.0;
        let page = SHORTCUT_PAGES - 1;
        let shortcuts = page_shortcuts(view.world, page);
        let width = 6.0 * SIZE + 5.0 * GAP;
        let pos = pos2(screen.center().x - width / 2.0 + 40.0, screen.bottom() - 2.0 * SIZE - GAP - 6.0);
        let icons: Vec<Option<egui::TextureId>> = (0..SHORTCUT_SLOTS_PER_PAGE).map(|slot| shortcuts.get(&slot).and_then(|s| self.shortcut_icon(view, s.kind))).collect();
        let alpha = self.layout.place(Elem::Bar).alpha;
        let mut used = None;
        egui::Area::new(egui::Id::new("m_bar")).fixed_pos(pos).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha);
            let (area, _) = ui.allocate_exact_size(vec2(width, 2.0 * SIZE + GAP), Sense::hover());
            for slot in 0..SHORTCUT_SLOTS_PER_PAGE {
                let rect = Rect::from_min_size(area.min + vec2((slot % 6) as f32 * (SIZE + GAP), (slot / 6) as f32 * (SIZE + GAP)), vec2(SIZE, SIZE));
                let response = ui.interact(rect, egui::Id::new(("m_bar", slot)), Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(2), Color32::from_rgba_premultiplied(10, 10, 14, 200));
                if let Some(texture) = icons[slot as usize] {
                    let tint = if response.is_pointer_button_down_on() { Color32::from_gray(140) } else { Color32::WHITE };
                    p.image(texture, rect.shrink(1.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
                }
                p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0, Color32::from_rgba_premultiplied(120, 120, 130, 200)), egui::StrokeKind::Inside);
                if shortcuts.get(&slot).is_some_and(|s| Self::shortcut_active(view, s.kind)) {
                    active_shine(p, rect, ui.ctx().input(|i| i.time), false);
                    ui.ctx().request_repaint();
                }
                if let Some(ShortcutKind::Item { object_id }) = shortcuts.get(&slot).map(|s| s.kind)
                    && let Some(item) = view.world.inventory.items.iter().find(|i| i.object_id == object_id).filter(|i| i.count > 1)
                {
                    outlined_text(p, pos2(rect.right() - 1.0, rect.bottom()), Align2::RIGHT_BOTTOM, &compact_count(item.count), 7.0);
                }
                if response.clicked() || response.long_touched() {
                    used = Some((slot, response.clicked()));
                }
            }
        });
        if let Some((slot, tap)) = used {
            match (shortcuts.get(&slot).copied(), tap) {
                (Some(shortcut), true) => match (shortcut.kind, self.shortcut_net(view, shortcut.kind)) {
                    (ShortcutKind::Action { id }, _) => self.use_action(view, id),
                    (_, Some(command)) => self.pending.push(HudOut::Net(command)),
                    (ShortcutKind::Macro { id }, None) => self.run_macro(view, id),
                    _ => {}
                },
                (Some(_), false) => self.pending.push(HudOut::Net(NetCommand::ShortcutDel { slot: page * SHORTCUT_SLOTS_PER_PAGE + slot })),
                (None, _) => {
                    // An empty slot: the picker puts its choice exactly there.
                    self.replace_page = Some(page);
                    self.replace_slot = Some(slot);
                    self.panel = Panel::Picker;
                }
            }
        }
    }

    /// Active buffs under the status panel: the icon with the time left under it.
    fn buffs(&mut self, ctx: &egui::Context, view: &MobileView) {
        if view.world.buffs.is_empty() {
            if self.editor.is_some() {
                self.placeholder(ctx, "m_buffs", Elem::Buffs, Rect::from_min_size(pos2(4.0 + STATUS_W + 4.0, 4.0), vec2(8.0 * 21.0, 21.0)));
            }
            return;
        }
        let elapsed = view.world.buffs_at.map_or(0, |at| at.elapsed().as_secs() as i32);
        let alpha_buffs = self.layout.place(Elem::Buffs).alpha;
        egui::Area::new(egui::Id::new("m_buffs")).fixed_pos(pos2(4.0 + STATUS_W + 4.0, 4.0)).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha_buffs);
            ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
            ui.set_max_width(8.0 * 21.0);
            ui.horizontal_wrapped(|ui| {
                for buff in &view.world.buffs {
                    let name = skill_name(view.tables, buff.skill_id, i32::from(buff.level));
                    let left = if buff.duration < 0 { String::new() } else { format_time((buff.duration - elapsed).max(0)) };
                    let icon = self.icon(skill_icon_name(view.tables, buff.skill_id, i32::from(buff.level)));
                    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    let p = ui.painter();
                    match icon {
                        Some(texture) => {
                            p.image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        None => {
                            p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgba_premultiplied(20, 30, 50, 200));
                            p.text(rect.center(), Align2::CENTER_CENTER, short(&name, 4), FontId::proportional(7.0), Color32::WHITE);
                        }
                    }
                    p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0, Color32::from_rgba_premultiplied(0, 0, 0, 200)), egui::StrokeKind::Inside);
                    outlined_text(p, pos2(rect.center().x, rect.bottom() + 1.0), Align2::CENTER_BOTTOM, &left, 6.5);
                }
            });
        });
    }

    /// Chat at the bottom left, as the phone clients: the lines in their channel's colour, the
    /// channel tabs under them and the input line at the bottom (a tap opens the keyboard).
    fn chat_box(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        const TABS: [(&str, Option<i32>); 5] = [("Todos", None), ("+Comércio", Some(8)), ("#Grupo", Some(3)), ("@Clã", Some(4)), ("$Aliança", Some(9))];
        let width = CHAT_W;
        let height = CHAT_H;
        let pos = pos2(4.0, screen.bottom() - height - 4.0);
        let alpha_chat = self.layout.place(Elem::Chat).alpha;
        egui::Area::new(egui::Id::new("m_chat")).fixed_pos(pos).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha_chat);
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let input = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 15.0), rect.max);
            let tabs = Rect::from_min_max(pos2(rect.left(), input.top() - 17.0), pos2(rect.right(), input.top() - 1.0));
            let lines_rect = Rect::from_min_max(rect.min, pos2(rect.right(), tabs.top() - 1.0));
            let p = ui.painter();
            p.rect_filled(lines_rect, CornerRadius::same(2), Color32::from_rgba_premultiplied(0, 0, 0, 130));
            p.rect_stroke(lines_rect, CornerRadius::same(2), Stroke::new(1.0, Color32::from_rgba_premultiplied(90, 90, 100, 160)), egui::StrokeKind::Inside);
            let tab_w = width / TABS.len() as f32;
            for (i, (label, _)) in TABS.iter().enumerate() {
                let tab = Rect::from_min_size(pos2(tabs.left() + i as f32 * tab_w, tabs.top()), vec2(tab_w - 2.0, tabs.height()));
                let selected = self.chat_tab == i;
                let p = ui.painter();
                p.rect_filled(tab, CornerRadius::same(2), if selected { Color32::from_rgba_premultiplied(70, 70, 80, 220) } else { Color32::from_rgba_premultiplied(12, 12, 16, 200) });
                p.rect_stroke(tab, CornerRadius::same(2), Stroke::new(1.0, Color32::from_rgba_premultiplied(120, 120, 130, 180)), egui::StrokeKind::Inside);
                p.text(tab.center(), Align2::CENTER_CENTER, *label, FontId::proportional(8.5), if selected { Color32::WHITE } else { Color32::from_gray(170) });
                if ui.interact(tab, egui::Id::new(("m_chat_tab", i)), Sense::click()).clicked() {
                    self.chat_tab = i;
                }
            }
            let filter = TABS[self.chat_tab].1;
            let line_h = 11.0;
            let shown = ((lines_rect.height() - 6.0) / line_h).floor().max(1.0) as usize;
            let lines: Vec<(String, Color32)> = view
                .chat
                .iter()
                .rev()
                .filter(|line| line.kind != killer_world::chat::CHAT_SYSTEM || self.layout.hide_system_box)
                .filter(|line| filter.is_none_or(|kind| line.kind == kind))
                .filter_map(|line| chat_text(line).map(|text| (text, chat_color(line))))
                .take(shown)
                .collect();
            let p = ui.painter().with_clip_rect(lines_rect);
            for (i, (line, color)) in lines.iter().rev().enumerate() {
                p.text(lines_rect.min + vec2(5.0, 3.0 + i as f32 * line_h), Align2::LEFT_TOP, short(line, 58), FontId::proportional(9.5), *color);
            }
            // The input line: the channel's sign and a hint; a tap opens the keyboard.
            let response = ui.interact(input, egui::Id::new("m_chat_line"), Sense::click());
            let p = ui.painter();
            p.rect_filled(input, CornerRadius::same(2), Color32::from_rgba_premultiplied(8, 8, 12, 210));
            p.rect_stroke(input, CornerRadius::same(2), Stroke::new(1.0, Color32::from_rgba_premultiplied(90, 90, 100, 160)), egui::StrokeKind::Inside);
            let sign = ["", "+", "#", "@", "$"][self.chat_tab];
            p.text(input.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, format!("{sign} toque para escrever"), FontId::proportional(8.5), Color32::from_gray(140));
            if response.clicked() {
                self.chat_open = true;
                self.chat_focus = true;
                self.chat_focus_tries = 0;
            }
        });
        if self.chat_open {
            self.chat_input(ctx, screen, TABS[self.chat_tab].1.unwrap_or(0), TABS[self.chat_tab].0);
        }
    }

    /// The line being typed, at the top of the screen where the phone's keyboard can't cover
    /// it. Sending, the × or putting the keyboard away closes it, and the keyboard with it.
    fn chat_input(&mut self, ctx: &egui::Context, screen: Rect, kind: i32, tab: &str) {
        let width = (screen.width() * 0.6).clamp(300.0, 560.0);
        let pos = pos2(screen.center().x - width / 2.0, screen.top() + 6.0);
        egui::Area::new(egui::Id::new("m_chat_input")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(14, 12, 10, 240))
                .stroke(Stroke::new(1.5, Color32::from_rgb(150, 125, 80)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(width - 12.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(tab).size(12.0).color(GOLD));
                        let edit = ui.add(
                            egui::TextEdit::singleline(&mut self.chat_text)
                                .desired_width(width - 190.0)
                                .font(FontId::proportional(15.0))
                                .hint_text("mensagem"),
                        );
                        // The first frame of a new area is a sizing pass that can't take focus,
                        // so keep asking until the field really has it: the keyboard then types
                        // straight into it, with no second tap.
                        if self.chat_focus {
                            self.chat_focus_tries += 1;
                            if edit.has_focus() || self.chat_focus_tries > 6 {
                                self.chat_focus = false;
                            } else {
                                edit.request_focus();
                            }
                        }
                        let mut typed_enter = false;
                        if !edit.has_focus() && !edit.lost_focus() {
                            // The keyboard types here even before the field takes focus.
                            ui.input(|i| {
                                for event in &i.events {
                                    match event {
                                        egui::Event::Text(text) => self.chat_text.push_str(text),
                                        egui::Event::Key { key: egui::Key::Backspace, pressed: true, .. } => {
                                            self.chat_text.pop();
                                        }
                                        egui::Event::Key { key: egui::Key::Enter, pressed: true, .. } => typed_enter = true,
                                        _ => {}
                                    }
                                }
                            });
                        }
                        let enter = typed_enter || (edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                        let send = text_button(ui, "Enviar", vec2(62.0, 30.0), false, Color32::from_rgb(40, 90, 55)) || enter;
                        let close = glyph_button(ui, Glyph::Close, vec2(36.0, 30.0));
                        if send {
                            let text = std::mem::take(&mut self.chat_text);
                            let trimmed = text.trim();
                            if let Some(command) = user_command(trimmed) {
                                // /loc, /unstuck…: the PC sends these as user commands, not chat.
                                self.pending.push(HudOut::Net(NetCommand::UserCommand { command }));
                            } else if let Some(command) = trimmed.strip_prefix("//") {
                                // GM commands go as the PC client sends them: //name args → admin_name args.
                                if !command.trim().is_empty() {
                                    self.pending.push(HudOut::Net(NetCommand::BypassBuildCmd { command: command.trim().to_string() }));
                                }
                            } else if let Some(name) = trimmed.strip_prefix('"').or_else(|| trimmed.strip_prefix("/tell ")) {
                                // "name message: a whisper, as on the PC.
                                let (target, message) = name.split_once(' ').unwrap_or((name, ""));
                                if !message.trim().is_empty() {
                                    self.pending.push(HudOut::Net(NetCommand::Say { text: message.trim().to_string(), kind: 2, target: target.to_string() }));
                                }
                            } else if !trimmed.is_empty() {
                                self.pending.push(HudOut::Net(NetCommand::Say { text, kind, target: String::new() }));
                            }
                            self.chat_open = false;
                        } else if close {
                            self.chat_open = false;
                        }
                    });
                });
        });
    }

    fn status_size(screen: Rect) -> Vec2 {
        vec2((screen.width() * 0.40).clamp(300.0, 380.0), screen.height() * 0.76)
    }

    fn framed_window(ctx: &egui::Context, id: &str, title: &str, screen: Rect, add: impl FnOnce(&mut egui::Ui)) -> bool {
        let size = Self::status_size(screen);
        Self::framed_window_sized(ctx, id, title, screen, size.x, size.y, add)
    }

    fn framed_window_sized(ctx: &egui::Context, id: &str, title: &str, screen: Rect, width: f32, height: f32, add: impl FnOnce(&mut egui::Ui)) -> bool {
        // Status, skills, actions, clan and quests share one window with the PC client's tab
        // row, so the window stays put while the tab changes.
        let hub: Option<usize> = if matches!(id, "m_html" | "m_win_tinfo") { None } else { ctx.data(|d| d.get_temp(egui::Id::new("m_hub"))) };
        let hub_icons: Vec<Option<egui::TextureId>> = ctx.data(|d| d.get_temp(egui::Id::new("m_hub_icons"))).unwrap_or_default();
        let id = if hub.is_some() { "m_win_hub" } else { id };
        // The size the player dragged the corner to, on top of the default.
        let grown: Vec2 = ctx.data(|d| d.get_temp(egui::Id::new((id, "grown")))).unwrap_or_default();
        let width = (width + grown.x).clamp(260.0, screen.width() - 8.0);
        let height = (height + grown.y).min(screen.height() - 24.0).max(160.0);
        let mut resized = Vec2::ZERO;
        let mut close = false;
        let mut dragged = Vec2::ZERO;
        // Centred on the screen; the menu, system menu and options open on the right, between
        // the minimap and the skill wheel, out of the way of the game.
        let right_side = matches!(id, "m_win_menu" | "m_win_system" | "m_win_options");
        let base = if right_side {
            pos2(screen.right() - width - 12.0, (screen.top() + MAP_SIZE + 40.0).min(screen.bottom() - height - 8.0).max(screen.top() + 8.0))
        } else {
            pos2(screen.center().x - width / 2.0, (screen.center().y - height / 2.0).max(screen.top() + 8.0))
        };
        let pos = window_pos(ctx, id, base, vec2(width, height), screen);
        egui::Area::new(egui::Id::new(id))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let frame = egui::Frame::new().fill(Color32::from_rgba_premultiplied(13, 20, 30, 241)).inner_margin(egui::Margin::same(10));
                let response = frame.show(ui, |ui| {
                    ui.set_width(width - 20.0);
                    ui.set_height(height - 20.0);
                    ui.horizontal(|ui| {
                        // The title bar is the handle: drag it to move the window.
                        let (bar, handle) = ui.allocate_exact_size(vec2(ui.available_width() - 46.0, 34.0), Sense::drag());
                        window_caption(ui, bar, title);
                        dragged = handle.drag_delta();
                        if glyph_button(ui, Glyph::Close, vec2(40.0, 34.0)) {
                            close = true;
                        }
                    });
                    ui.add(egui::Separator::default().spacing(6.0));
                    if let Some(open) = hub {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for (i, label) in HUB_TABS.iter().map(|t| t.0).enumerate() {
                                let (rect, response) = ui.allocate_exact_size(vec2(46.0, 40.0), Sense::click());
                                let on = open == i;
                                let p = ui.painter();
                                let fill = if on { Color32::from_rgb(86, 68, 36) } else if response.is_pointer_button_down_on() { Color32::from_rgb(50, 42, 30) } else { Color32::from_rgb(26, 23, 19) };
                                p.rect(rect, CornerRadius::same(4), fill, Stroke::new(if on { 2.0 } else { 1.0 }, if on { GOLD } else { EDGE }), egui::StrokeKind::Inside);
                                match hub_icons.get(i).copied().flatten() {
                                    Some(texture) => {
                                        let tint = if on { Color32::WHITE } else { Color32::from_gray(150) };
                                        p.image(texture, Rect::from_center_size(rect.center(), vec2(32.0, 32.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(MENU_ICON_UV, MENU_ICON_UV)), tint);
                                    }
                                    None => {
                                        p.text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.0), if on { GOLD } else { Color32::from_gray(170) });
                                    }
                                }
                                if response.clicked() && !on {
                                    ctx.data_mut(|d| d.insert_temp(egui::Id::new("m_hub_click"), i));
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }
                    if matches!(id, "m_win_menu" | "m_win_system" | "m_win_options" | "m_win_petition") {
                        egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, add);
                    } else {
                        add(ui);
                    }
                });
                window_trim(ui.painter(), response.response.rect);
                // The corner grip: drag it to make the window bigger or smaller.
                let frame = response.response.rect;
                // It straddles the corner, so it never sits on a button of the window.
                let grip = Rect::from_min_max(frame.right_bottom() - vec2(10.0, 10.0), frame.right_bottom() + vec2(18.0, 18.0));
                // Claimed as part of the window, so a touch there is the window's, not the game's.
                let handle = ui.allocate_rect(grip, Sense::drag());
                resized = handle.drag_delta();
                let p = ui.painter();
                let color = if handle.dragged() { GOLD } else { Color32::from_rgb(190, 165, 110) };
                let corner = frame.right_bottom() + vec2(6.0, 6.0);
                p.circle_filled(corner, 11.0, Color32::from_rgba_unmultiplied(13, 20, 30, 230));
                p.circle_stroke(corner, 11.0, Stroke::new(1.5, color));
                for i in 0..2 {
                    let d = 3.0 + i as f32 * 4.0;
                    p.line_segment([corner + vec2(-d, 5.0), corner + vec2(5.0, -d)], Stroke::new(1.8, color));
                }
            });
        move_window(ctx, id, dragged);
        if resized != Vec2::ZERO {
            ctx.data_mut(|d| {
                let grown = d.get_temp_mut_or_default::<Vec2>(egui::Id::new((id, "grown")));
                *grown += resized;
                grown.x = grown.x.clamp(-600.0, 2000.0);
                grown.y = grown.y.clamp(-600.0, 2000.0);
            });
        }
        close
    }

    /// The status tab, laid out like the PC client's: name and clan, level and class, the
    /// four bars, then combat, basic and social stats in dark boxes.
    fn character_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let closed = Self::framed_window(ctx, "m_win_character", "Status", screen, |ui| {
            let s = &view.world.stats;
            let Some(me) = view.world.me.as_ref() else { return };
            let class_id = match me.kind {
                EntityKind::Player { class_id, .. } => class_id,
                _ => 0,
            };
            let class = view.tables.and_then(|t| u32::try_from(class_id).ok().and_then(|c| t.sysstring.get(&(killer_ui::gm_event::CLASS_NAME_BASE + c)).cloned())).unwrap_or_default();
            let clan = view.world.pledge.as_ref().filter(|p| p.clan_id != 0).and_then(|p| view.world.pledges.get(&p.clan_id).map(|r| r.name.clone())).unwrap_or_else(|| "—".into());
            let exp = view.world.user_extras.as_ref().map_or(0.0, |extras| extras.exp_percent);
            egui::ScrollArea::vertical().id_salt("status_scroll").auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&me.name).size(15.0).color(Color32::WHITE).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(format!("Clã  {clan}")).size(12.0).color(Color32::from_gray(190)));
                    });
                });
                ui.label(egui::RichText::new(format!("Nv {}  {class}", me.level)).size(13.0).color(GOLD));
                let width = ui.available_width();
                let half = (width - 8.0) / 2.0;
                let (bars, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
                let p = ui.painter();
                let bar = |col: f32, row: f32| Rect::from_min_size(bars.min + vec2(col * (half + 8.0), row * 20.0), vec2(half, 16.0));
                draw_bar(p, bar(0.0, 0.0), me.hp, Color32::from_rgb(190, 40, 40), "HP");
                draw_bar(p, bar(1.0, 0.0), me.cp, Color32::from_rgb(210, 150, 40), "CP");
                draw_bar(p, bar(0.0, 1.0), me.mp, Color32::from_rgb(40, 90, 200), "MP");
                let exp_rect = bar(1.0, 1.0);
                p.rect_filled(exp_rect, CornerRadius::same(2), Color32::from_gray(28));
                p.rect_filled(Rect::from_min_size(exp_rect.min, vec2(exp_rect.width() * (exp as f32 / 100.0).clamp(0.0, 1.0), exp_rect.height())), CornerRadius::same(2), Color32::from_rgb(150, 140, 200));
                p.text(exp_rect.center(), Align2::CENTER_CENTER, format!("EXP {exp:.2}%   SP {}", s.sp), FontId::proportional(10.5), Color32::WHITE);
                let section = |ui: &mut egui::Ui, title: &str, rows: &[(&str, String, &str, String)]| {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(title).size(12.5).color(GOLD));
                    egui::Frame::new().fill(Color32::from_rgb(16, 15, 13)).stroke(Stroke::new(1.0, EDGE)).corner_radius(CornerRadius::same(3)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::Grid::new(title).num_columns(4).spacing(vec2(10.0, 4.0)).min_col_width((ui.available_width() - 30.0) / 4.0).show(ui, |ui| {
                            for (a, va, b, vb) in rows {
                                ui.label(egui::RichText::new(*a).size(12.0).color(Color32::from_gray(185)));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(va).size(12.0).color(Color32::WHITE)));
                                ui.label(egui::RichText::new(*b).size(12.0).color(Color32::from_gray(185)));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(egui::RichText::new(vb).size(12.0).color(Color32::WHITE)));
                                ui.end_row();
                            }
                        });
                    });
                };
                let n = |v: i32| v.to_string();
                section(ui, "Combate", &[
                    ("P. Atk.", n(s.p_atk), "M. Atk.", n(s.m_atk)),
                    ("P. Def.", n(s.p_def), "M. Def.", n(s.m_def)),
                    ("Precisão", n(s.accuracy), "Evasão", n(s.evasion)),
                    ("Crítico", n(s.critical), "Velocidade", n(me.run_speed)),
                    ("Vel. Atk.", n(s.atk_spd), "Vel. Cast.", n(s.cast_spd)),
                ]);
                section(ui, "Básico", &[("STR", n(s.str_), "DEX", n(s.dex)), ("CON", n(s.con), "INT", n(s.int_)), ("WIT", n(s.wit), "MEN", n(s.men))]);
                let weight = if s.max_load > 0 { format!("{:.0}%", s.load as f32 * 100.0 / s.max_load as f32) } else { "—".into() };
                section(ui, "Social", &[("Karma", n(me.karma), "Modo PvP", if me.pvp_flag != 0 { "sim".into() } else { "não".into() }), ("Peso", weight, "Alcance", n(s.attack_range))]);
            });
        });
        if closed {
            self.panel = Panel::None;
        }
    }

    /// The NPC dialog, on the left like the PC client's: a tall dark window with a gold frame.
    fn html_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(html) = view.world.npc_html.as_ref() else { return };
        let title = match html.npc_object_id {
            0 => "Comunidade".to_string(),
            HELP_PAGE_ID => "Ajuda".to_string(),
            id => view.world.entity(id).map(|e| entity_name(e, view.tables)).filter(|n| !n.is_empty()).unwrap_or_else(|| "NPC".into()),
        };
        let sysstring = |id: u32| view.tables.and_then(|t| t.sysstring.get(&id).cloned());
        let nodes = self.dialog.nodes(&html.html, &sysstring).to_vec();
        let mut clicked = None;
        let close = Self::framed_window(ctx, "m_html", &title, screen, |ui| {
            egui::ScrollArea::vertical().id_salt(("npc", html.npc_object_id)).auto_shrink([false, false]).show(ui, |ui| {
                clicked = crate::npc_html::show(ui, &nodes, &mut self.dialog.fields);
            });
        });
        if let Some(action) = clicked
            && let Some(command) = crate::npc_html::action(&action, &self.dialog.fields)
        {
            self.pending.push(HudOut::Net(command));
        }
        if close {
            self.pending.push(HudOut::CloseHtml);
        }
    }

    /// Moves and scales each part's egui layers to where the player put it.
    fn apply_layout(&self, ctx: &egui::Context) {
        let zoom = egui::emath::TSTransform::from_scaling(self.k);
        for elem in Elem::all() {
            let place = self.layout.place(elem);
            let transform = if place.hidden {
                // Off the screen: not drawn where anyone can see or touch it.
                egui::emath::TSTransform::from_translation(vec2(-100_000.0, -100_000.0))
            } else {
                self.bounds.get(&elem).map_or(egui::emath::TSTransform::IDENTITY, |bounds| place.transform(elem, *bounds))
            };
            for id in elem.area_ids() {
                ctx.set_transform_layer(egui::LayerId::new(egui::Order::Middle, id), zoom * transform);
            }
            ctx.set_transform_layer(egui::LayerId::new(egui::Order::Foreground, egui::Id::new(("m_edit", elem.key().as_str()))), zoom);
        }
        // The HUD's own pop-ups are laid out on the same page.
        for (order, id) in [
            (egui::Order::Foreground, "m_chat_input"),
            (egui::Order::Foreground, "m_death"),
            (egui::Order::Tooltip, "m_slot_menu"),
            (egui::Order::Tooltip, "m_quit"),
            (egui::Order::Tooltip, "m_editor"),
        ] {
            ctx.set_transform_layer(egui::LayerId::new(order, egui::Id::new(id)), zoom);
        }
    }

    fn record_bounds(&mut self, ctx: &egui::Context) {
        for elem in Elem::all() {
            let rects: Vec<Rect> = elem.area_ids().into_iter().filter_map(|id| ctx.memory(|m| m.area_rect(id))).collect();
            if let Some(first) = rects.first() {
                let bounds = rects.iter().fold(*first, |acc, r| acc.union(*r));
                self.bounds.insert(elem, bounds);
            }
        }
    }

    /// Stands in for a part with nothing to show (no target, no buffs) while editing.
    fn placeholder(&mut self, ctx: &egui::Context, id: &str, elem: Elem, rect: Rect) {
        let alpha = self.layout.place(elem).alpha;
        egui::Area::new(egui::Id::new(id)).fixed_pos(rect.min).order(egui::Order::Middle).show(ctx, |ui| {
            ui.multiply_opacity(alpha);
            let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
            gold_frame(ui.painter(), rect);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, elem.label(), FontId::proportional(13.0), Color32::from_gray(190));
        });
    }

    /// An Alt+C action. Attack, next target, pick up and assist run on the client, as the PC's
    /// do (the server knows nothing of them); the rest go to the server.
    pub(crate) fn use_action(&mut self, view: &MobileView, id: i32) {
        match id {
            2 => self.pending.push(HudOut::Button(crate::touch_hud::Button::Attack)),
            4 => self.pending.push(HudOut::Button(crate::touch_hud::Button::Target)),
            5 => self.pending.push(HudOut::Button(crate::touch_hud::Button::Pickup)),
            6 => {
                if let Some(object_id) = view.world.assist_target() {
                    self.pending.push(HudOut::Act(object_id));
                }
            }
            _ => self.pending.push(HudOut::Net(NetCommand::UseAction { id, ctrl: self.ctrl, shift: self.shift })),
        }
    }

    /// Whether acting on `object_id` should be a forced attack (CTRL held, or PvP on a player).
    pub fn forces_attack(&self, world: &World, object_id: i32) -> bool {
        self.ctrl || (self.pvp && world.entity(object_id).is_some_and(|e| matches!(e.kind, EntityKind::Player { .. })) && world.me.as_ref().is_some_and(|me| me.object_id != object_id))
    }

    /// How much a finger's drag turns the camera (1.0 = as the PC's mouse).
    pub fn camera_sensitivity(&self) -> f32 {
        f32::from(if self.layout.camera_speed == 0 { 100 } else { self.layout.camera_speed }) / 100.0
    }

    /// The graphics quality saved in Opções.
    pub fn graphics(&self) -> u8 {
        self.layout.graphics
    }

    /// Entering the game again: windows, picks, chat and auto-hunt start over.
    pub fn new_session(&mut self) {
        self.panel = Panel::None;
        self.picked = None;
        self.chat_open = false;
        self.chat_text.clear();
        self.editor = None;
        self.macro_edit = None;
        self.shop_seen = None;
        self.shop_pick = None;
        self.teleport_pick = None;
        self.target_info = false;
        self.auto_play = false;
        self.slot_menu = None;
        self.replace_slot = None;
        self.auto_play_sent = (f64::NEG_INFINITY, 0);
        self.pending.clear();
    }

    /// The phone's Back key, as the PC's Esc: closes what is open, else opens the system menu.
    pub fn on_back(&mut self) {
        if self.editor.is_some() {
            return;
        }
        if self.chat_open {
            self.chat_open = false;
        } else if self.panel != Panel::None {
            self.panel = Panel::None;
            self.macro_edit = None;
        } else {
            self.open_panel(Panel::System);
        }
    }

    /// The padlock: flips the phone's bars and saves the choice at once.
    fn toggle_lock(&mut self) {
        self.layout.show_system_bars = !self.layout.show_system_bars;
        self.pending.push(HudOut::Immersive(!self.layout.show_system_bars));
        if let Some(editor) = self.editor.as_mut() {
            editor.saved.show_system_bars = self.layout.show_system_bars;
        }
        if let Some(path) = &self.layout_path {
            let mut saved = self.editor.as_ref().map_or_else(|| self.layout.clone(), |e| e.saved.clone());
            saved.show_system_bars = self.layout.show_system_bars;
            if let Err(error) = saved.save(path) {
                log::warn!("não deu pra salvar o cadeado em {}: {error}", path.display());
            }
        }
    }

    fn start_editing(&mut self) {
        self.editor = Some(Editor { saved: self.layout.clone(), selected: None, collapsed: false, confirm_exit: false, saved_at: None });
        self.panel = Panel::None;
        self.chat_open = false;
    }

    fn save_layout(&mut self) -> bool {
        let Some(path) = self.layout_path.clone() else { return false };
        match self.layout.save(&path) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("não deu pra salvar o HUD em {}: {error}", path.display());
                false
            }
        }
    }

    /// A frame over each part: drag it to move it, tap it to pick it for the sliders.
    fn edit_overlay(&mut self, ctx: &egui::Context, screen: Rect) {
        let selected = self.editor.as_ref().and_then(|e| e.selected);
        let mut order: Vec<Elem> = Elem::all().into_iter().filter(|e| Some(*e) != selected && !self.layout.place(*e).hidden).collect();
        order.extend(selected);
        for elem in order {
            let Some(bounds) = self.bounds.get(&elem).copied() else { continue };
            let place = self.layout.place(elem);
            let drawn = place.transform(elem, bounds) * bounds;
            let is_selected = selected == Some(elem);
            let mut picked = false;
            let mut delta = Vec2::ZERO;
            egui::Area::new(egui::Id::new(("m_edit", elem.key().as_str()))).fixed_pos(drawn.min).order(egui::Order::Foreground).show(ctx, |ui| {
                let (rect, response) = ui.allocate_exact_size(drawn.size(), Sense::click_and_drag());
                let p = ui.painter();
                let (fill, stroke) = if is_selected {
                    (Color32::from_rgba_unmultiplied(255, 184, 0, 40), Stroke::new(2.5, Color32::from_rgb(255, 190, 0)))
                } else {
                    (Color32::from_rgba_unmultiplied(255, 255, 255, 14), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 150)))
                };
                p.rect(rect, CornerRadius::same(4), fill, stroke, egui::StrokeKind::Inside);
                if is_selected {
                    let label = format!("{}  {:.0}%", elem.label(), place.scale * 100.0);
                    let galley = p.layout_no_wrap(label, FontId::proportional(10.0), Color32::BLACK);
                    let tag = Rect::from_min_size(rect.left_top(), galley.size() + vec2(8.0, 4.0));
                    p.rect_filled(tag, CornerRadius::same(3), Color32::from_rgb(255, 190, 0));
                    p.galley(tag.min + vec2(4.0, 2.0), galley, Color32::BLACK);
                }
                if response.drag_started() || response.clicked() || response.is_pointer_button_down_on() && !is_selected {
                    picked = true;
                }
                if response.dragged() {
                    delta = response.drag_delta();
                }
            });
            if picked || delta != Vec2::ZERO {
                let editor = self.editor.as_mut().expect("editing");
                editor.selected = Some(elem);
                editor.confirm_exit = false;
            }
            if delta != Vec2::ZERO {
                let moved = Place { dx: place.dx + delta.x, dy: place.dy + delta.y, ..place };
                let moved = crate::hud_layout::keep_on_screen(elem, moved, bounds, screen);
                self.layout.profile_mut().set(elem, moved);
            }
        }
    }

    /// The editor's bar at the top: the two profiles, Sair / Restaurar / Salvar and the
    /// sliders for the picked part.
    fn editor_panel(&mut self, ctx: &egui::Context, screen: Rect) {
        const YELLOW: Color32 = Color32::from_rgb(255, 184, 0);
        let Some(mut editor) = self.editor.clone() else { return };
        let now = ctx.input(|i| i.time);
        let width = (screen.width() * 0.42).clamp(300.0, 380.0);
        let pos = pos2(screen.center().x - width / 2.0, screen.top());
        let mut exit: Option<bool> = None;
        egui::Area::new(egui::Id::new("m_editor")).fixed_pos(pos).order(egui::Order::Tooltip).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if !editor.collapsed {
                let frame = egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(14, 13, 12, 236))
                    .stroke(Stroke::new(1.5, Color32::from_rgb(150, 125, 80)))
                    .corner_radius(CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 })
                    .inner_margin(egui::Margin::same(10));
                frame.show(ui, |ui| {
                    ui.set_width(width - 20.0);
                    let inner = width - 20.0;
                    // The two profiles.
                    let (tabs, _) = ui.allocate_exact_size(vec2(inner, 30.0), Sense::hover());
                    for i in 0..2 {
                        let rect = Rect::from_min_size(tabs.min + vec2(i as f32 * inner / 2.0, 0.0), vec2(inner / 2.0, 30.0));
                        let active = self.layout.active == i;
                        let response = ui.interact(rect, egui::Id::new(("m_editor_tab", i)), Sense::click());
                        let p = ui.painter();
                        p.rect(rect, CornerRadius::same(3), if active { YELLOW } else { Color32::from_gray(28) }, Stroke::new(1.0, Color32::from_gray(70)), egui::StrokeKind::Inside);
                        p.text(rect.center(), Align2::CENTER_CENTER, format!("HUD {}", i + 1), FontId::proportional(15.0), if active { Color32::BLACK } else { Color32::from_gray(150) });
                        if response.clicked() && !active {
                            self.layout.active = i;
                            editor.confirm_exit = false;
                        }
                    }
                    let changed = self.layout != editor.saved;
                    let third = (inner - 12.0) / 3.0;
                    ui.horizontal(|ui| {
                        let exit_label = if editor.confirm_exit { "Sair sem salvar?" } else { "Sair" };
                        let exit_fill = if editor.confirm_exit { Color32::from_rgb(130, 35, 28) } else { PANEL };
                        if text_button(ui, exit_label, vec2(third, 32.0), false, exit_fill) {
                            if changed && !editor.confirm_exit {
                                editor.confirm_exit = true;
                            } else {
                                exit = Some(false);
                            }
                        }
                        if text_button(ui, "Restaurar", vec2(third, 32.0), false, PANEL) {
                            *self.layout.profile_mut() = Default::default();
                            editor.confirm_exit = false;
                        }
                        let shown_saved = editor.saved_at.is_some_and(|at| now - at < 1.5) && !changed;
                        let save_label = if shown_saved { "Salvo!" } else { "Salvar" };
                        let save_fill = if changed { Color32::from_rgb(40, 100, 55) } else { Color32::from_gray(30) };
                        if text_button(ui, save_label, vec2(third, 32.0), false, save_fill) && changed && self.save_layout() {
                            editor.saved = self.layout.clone();
                            editor.saved_at = Some(now);
                            editor.confirm_exit = false;
                        }
                    });
                    ui.add(egui::Separator::default().spacing(4.0));
                    match editor.selected {
                        Some(elem) => {
                            let mut place = self.layout.place(elem);
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(elem.label()).size(14.0).color(GOLD).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if text_button(ui, "Lixeira", vec2(76.0, 26.0), false, Color32::from_rgb(130, 35, 28)) {
                                        place.hidden = true;
                                    }
                                    if text_button(ui, "Padrão", vec2(70.0, 26.0), false, PANEL) {
                                        place = Place::default();
                                    }
                                });
                            });
                            let visuals = ui.visuals_mut();
                            visuals.selection.bg_fill = YELLOW;
                            visuals.slider_trailing_fill = true;
                            visuals.widgets.inactive.bg_fill = Color32::from_gray(10);
                            ui.spacing_mut().slider_width = inner;
                            ui.spacing_mut().slider_rail_height = 10.0;
                            ui.spacing_mut().interact_size.y = 24.0;
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let slider_row = |ui: &mut egui::Ui, label: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>| {
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(label).size(13.0).color(Color32::WHITE));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(egui::RichText::new(format!("{:.0}%", *value)).size(13.0).color(Color32::WHITE));
                                    });
                                });
                                ui.add(egui::Slider::new(value, range).show_value(false)).changed()
                            };
                            let mut alpha = place.alpha * 100.0;
                            let mut size = place.scale * 100.0;
                            if slider_row(ui, "Transparência", &mut alpha, crate::hud_layout::MIN_ALPHA * 100.0..=100.0) {
                                place.alpha = alpha / 100.0;
                            }
                            if slider_row(ui, "Tamanho", &mut size, crate::hud_layout::MIN_SCALE * 100.0..=crate::hud_layout::MAX_SCALE * 100.0) {
                                place.scale = size / 100.0;
                            }
                            if place != self.layout.place(elem) {
                                if let Some(bounds) = self.bounds.get(&elem)
                                    && !place.hidden
                                {
                                    place = crate::hud_layout::keep_on_screen(elem, place, *bounds, screen);
                                }
                                if place.hidden {
                                    editor.selected = None;
                                }
                                self.layout.profile_mut().set(elem, place);
                                editor.confirm_exit = false;
                            }
                        }
                        None => {
                            ui.label(egui::RichText::new("Toque numa parte do HUD para escolher; arraste para mover.").size(13.0).color(Color32::from_gray(190)));
                        }
                    }
                    // How the character walks: tapping the ground and the joystick, or the
                    // joystick alone (so a missed tap on a monster never walks off).
                    ui.add(egui::Separator::default().spacing(4.0));
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Modo de andar:").size(12.0).color(Color32::from_gray(190)));
                        for (mode, label, w) in [(0u8, "Toque + joystick", 130.0), (2, "Só toque", 80.0), (1, "Só joystick", 95.0)] {
                            if text_button(ui, label, vec2(w, 26.0), self.layout.walk_mode == mode, Color32::from_rgb(40, 60, 90)) {
                                self.layout.walk_mode = mode;
                                editor.confirm_exit = false;
                            }
                        }
                    });
                    // What was taken off: a tap puts it back where it was.
                    let hidden: Vec<Elem> = Elem::all().into_iter().filter(|e| self.layout.place(*e).hidden).collect();
                    if !hidden.is_empty() {
                        ui.add(egui::Separator::default().spacing(4.0));
                        ui.label(egui::RichText::new("Fora da tela (toque para pôr de volta):").size(12.0).color(Color32::from_gray(190)));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            for elem in hidden {
                                let label = format!("+ {}", elem.label());
                                let w = (label.chars().count() as f32 * 7.0 + 16.0).max(60.0);
                                if text_button(ui, &label, vec2(w, 26.0), false, Color32::from_rgb(40, 80, 50)) {
                                    let place = Place { hidden: false, ..self.layout.place(elem) };
                                    self.layout.profile_mut().set(elem, place);
                                    editor.selected = Some(elem);
                                    editor.confirm_exit = false;
                                }
                            }
                        });
                    }
                });
            }
            // The tab that folds the bar away, so it doesn't hide what is under it.
            let (tab, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
            let tab = Rect::from_center_size(pos2(tab.center().x, tab.top() + 11.0), vec2(64.0, 22.0));
            let p = ui.painter();
            p.rect_filled(tab, CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 }, Color32::from_rgba_unmultiplied(14, 13, 12, 236));
            let c = tab.center();
            let d = if editor.collapsed { 1.0 } else { -1.0 };
            let stroke = Stroke::new(2.5, Color32::WHITE);
            p.line_segment([c + vec2(-8.0, -3.0 * d), c + vec2(0.0, 4.0 * d)], stroke);
            p.line_segment([c + vec2(0.0, 4.0 * d), c + vec2(8.0, -3.0 * d)], stroke);
            if response.clicked() && response.interact_pointer_pos().is_some_and(|at| tab.expand(12.0).contains(at)) {
                editor.collapsed = !editor.collapsed;
            }
        });
        match exit {
            Some(_) => {
                self.layout = editor.saved.clone();
                self.editor = None;
            }
            None => self.editor = Some(editor),
        }
    }

    /// The loading screen: one of the client's loading pictures over the whole screen, picked by
    /// the place being loaded, with the name of the place and a moving bar.
    pub fn paint_loading(&mut self, ctx: &egui::Context, client_root: &std::path::Path, label: &str) {
        if self.entered {
            // A teleport: plain black until the new place is ready, as the PC does.
            let screen = ctx.content_rect();
            egui::Area::new(egui::Id::new("m_loading")).fixed_pos(screen.min).order(egui::Order::Foreground).show(ctx, |ui| {
                ui.painter().rect_filled(screen, CornerRadius::ZERO, Color32::BLACK);
                ui.allocate_rect(screen, Sense::click_and_drag());
            });
            return;
        }
        // (texture, used width, used height, texture size): the pictures sit in the top-left of
        // a bigger texture.
        const PICTURES: [(&str, f32, f32, f32); 10] = [
            ("L2Font-eu.Loading_Default_0000_001", 1920.0, 1080.0, 2048.0),
            ("L2Font-eu.Loading_Hunt_4184_001", 1024.0, 768.0, 1024.0),
            ("L2Font-eu.Loading_Hunt_4184_002", 1024.0, 768.0, 1024.0),
            ("L2Font-eu.Loading_Hunt_4184_003", 1024.0, 768.0, 1024.0),
            ("L2Font-eu.Loading_Hunt_4184_004", 1024.0, 768.0, 1024.0),
            ("L2Font-eu.Loading_Hunt_4184_005", 1024.0, 768.0, 1024.0),
            ("L2Font-eu.Loading_Hunt_4184_006", 1024.0, 768.0, 1024.0),
            ("L2Font-eu.Loading_Hunt_4184_007", 1024.0, 768.0, 1024.0),
            ("L2Font-eu.Loading_Hunt_4184_008", 1024.0, 768.0, 1024.0),
            ("L2Font-eu.Loading_Hunt_0140_001", 1024.0, 768.0, 1024.0),
        ];
        self.icons.get_or_insert_with(|| crate::hud_icons::HudIcons::new(client_root.to_path_buf())).poll(ctx);
        let pick = *self.loading_pick.get_or_insert_with(|| {
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as usize) % PICTURES.len()
        });
        let _ = label;
        let (name, w, h, size) = PICTURES[pick];
        let texture = self.icon(Some(name.to_string())).or_else(|| self.icon(Some(PICTURES[0].0.to_string())));
        let (w, h, size) = if texture.is_some() && self.icon(Some(name.to_string())).is_none() { (PICTURES[0].1, PICTURES[0].2, PICTURES[0].3) } else { (w, h, size) };
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::new("m_loading")).fixed_pos(screen.min).order(egui::Order::Background).interactable(false).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
            if let Some(texture) = texture {
                // Cover the screen keeping the picture's shape.
                let aspect = w / h;
                let (dw, dh) = if rect.width() / rect.height() > aspect { (rect.width(), rect.width() / aspect) } else { (rect.height() * aspect, rect.height()) };
                let dest = Rect::from_center_size(rect.center(), vec2(dw, dh));
                p.image(texture, dest, Rect::from_min_max(pos2(0.0, 0.0), pos2(w / size, h / size)), Color32::WHITE);
            }
            // A dark band at the bottom with the text and a bar that runs.
            let band = Rect::from_min_max(pos2(rect.left(), rect.bottom() - rect.height() * 0.12), rect.max);
            p.rect_filled(band, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0, 0, 0, 170));
            let text_size = (rect.height() * 0.035).clamp(14.0, 40.0);
            p.text(pos2(band.center().x, band.top() + band.height() * 0.35), Align2::CENTER_CENTER, label, FontId::proportional(text_size), Color32::from_rgb(235, 215, 170));
            let bar = Rect::from_center_size(pos2(band.center().x, band.top() + band.height() * 0.72), vec2(rect.width() * 0.4, (text_size * 0.3).max(4.0)));
            p.rect_filled(bar, CornerRadius::same(3), Color32::from_gray(40));
            let t = (ctx.input(|i| i.time) * 0.6).fract() as f32;
            let run = Rect::from_min_size(pos2(bar.left() + bar.width() * (t * 1.25 - 0.25).max(0.0), bar.top()), vec2(bar.width() * 0.25, bar.height()));
            p.rect_filled(run.intersect(bar), CornerRadius::same(3), GOLD);
        });
        ctx.request_repaint();
    }

    /// The client's own login and character-select art (LogBG), behind the lobby panels, for
    /// when the 3D lobby is not there to show.
    pub fn paint_lobby_backdrop(&mut self, ctx: &egui::Context, client_root: &std::path::Path, name: &str) {
        self.icons.get_or_insert_with(|| crate::hud_icons::HudIcons::new(client_root.to_path_buf())).poll(ctx);
        let texture = self.icon(Some(format!("LogBG.{name}")));
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::new("m_lobby_backdrop")).fixed_pos(screen.min).order(egui::Order::Background).interactable(false).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::ZERO, Color32::BLACK);
            if let Some(texture) = texture {
                let aspect = 2.0;
                let (dw, dh) = if rect.width() / rect.height() > aspect { (rect.width(), rect.width() / aspect) } else { (rect.height() * aspect, rect.height()) };
                p.image(texture, Rect::from_center_size(rect.center(), vec2(dw, dh)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
        });
        if texture.is_none() {
            ctx.request_repaint();
        }
    }

    /// What a tap on a shortcut sends: shots switch their automatic use on and off (and glow
    /// while on), as on the PC; the rest as before.
    fn shortcut_net(&self, view: &MobileView, kind: ShortcutKind) -> Option<NetCommand> {
        if let ShortcutKind::Item { object_id } = kind
            && let Some(item) = view.world.inventory.items.iter().find(|i| i.object_id == object_id)
            && let Some(shot) = shot_kind(view.tables, item.item_id)
        {
            let on = view.world.combat.auto_soulshots.get(&item.item_id).copied().unwrap_or(false);
            return Some(if l2_dat::classic_protocol().is_some() {
                NetCommand::AutoShotClassic { item_id: item.item_id, enable: !on, kind: shot }
            } else {
                NetCommand::AutoSoulShot { item_id: item.item_id, enable: !on }
            });
        }
        let ctrl = self.ctrl || view.world.target.is_some_and(|t| self.forces_attack(view.world, t));
        shortcut_command(kind, ctrl, self.shift)
    }

    /// A shortcut that is "on": a shot in automatic use, or a skill whose effect is on me.
    fn shortcut_active(view: &MobileView, kind: ShortcutKind) -> bool {
        match kind {
            ShortcutKind::Item { object_id } => view
                .world
                .inventory
                .items
                .iter()
                .find(|i| i.object_id == object_id)
                .is_some_and(|i| view.world.combat.auto_soulshots.get(&i.item_id).copied().unwrap_or(false)),
            ShortcutKind::Skill { skill_id, .. } => view.world.buffs.iter().any(|b| b.skill_id == skill_id),
            _ => false,
        }
    }

    fn icon(&mut self, name: Option<String>) -> Option<egui::TextureId> {
        self.icons.as_mut()?.get(&name?)
    }

    fn shortcut_icon(&mut self, view: &MobileView, kind: ShortcutKind) -> Option<egui::TextureId> {
        let name = match kind {
            ShortcutKind::Skill { skill_id, level } => skill_icon_name(view.tables, skill_id, level),
            ShortcutKind::Item { object_id } => view.world.inventory.items.iter().find(|i| i.object_id == object_id).and_then(|i| item_icon_name(view.tables, i.item_id)),
            ShortcutKind::Action { id } => action_icon_name(view.tables, id),
            ShortcutKind::Macro { id } => view.world.macros.macros.iter().find(|m| m.id == id).map(|m| macro_icon_name(m.icon)),
            _ => None,
        };
        self.icon(name)
    }

    fn toggle(&mut self, panel: Panel) {
        if self.panel == panel {
            self.panel = Panel::None;
        } else {
            self.open_panel(panel);
        }
    }

    /// Puts a skill (kind 2) or item (kind 1) on the first free slot of the shown page, through
    /// the server so it is kept like the PC client's shortcuts.
    fn add_shortcut(&mut self, view: &MobileView, kind: i32, id: i32, level: i32) {
        let used = page_shortcuts(view.world, self.page);
        if let Some(slot) = self.replace_slot.take() {
            let character_type = if kind == 2 { level } else { 1 };
            let page = self.replace_page.take().unwrap_or(self.page);
            self.pending.push(HudOut::Net(NetCommand::ShortcutReg { kind, slot: page * SHORTCUT_SLOTS_PER_PAGE + slot, id, character_type }));
            self.panel = Panel::None;
            return;
        }
        if let Some(free) = (0..WHEEL_SLOTS as i32).find(|slot| !used.contains_key(slot)) {
            let character_type = if kind == 2 { level } else { 1 };
            self.pending.push(HudOut::Net(NetCommand::ShortcutReg { kind, slot: self.page * SHORTCUT_SLOTS_PER_PAGE + free, id, character_type }));
        }
        if self.panel == Panel::Picker {
            self.panel = Panel::None;
        }
    }

    /// One window for everything a wheel slot can hold, as the PC's shortcut bar takes skills,
    /// actions, items and macros alike.
    fn picker_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        const TABS: [&str; 4] = ["Skills", "Ações", "Inventário", "Macros"];
        // (kind, id, level, icon, name)
        let entries: Vec<(i32, i32, i32, Option<String>, String)> = match self.picker_tab {
            0 => view.world.skills.iter().filter(|s| !s.passive).map(|s| (2, s.id, s.level, skill_icon_name(view.tables, s.id, s.level), skill_name(view.tables, s.id, s.level))).collect(),
            1 => view
                .tables
                .map(|t| t.actions.iter().filter(|a| !a.name.is_empty()).map(|a| (3, a.id as i32, 0, (!a.icon.is_empty()).then(|| a.icon.clone()), a.name.clone())).collect())
                .unwrap_or_default(),
            2 => view.world.inventory.items.iter().map(|i| (1, i.object_id, 0, item_icon_name(view.tables, i.item_id), item_name(view.tables, i.item_id))).collect(),
            _ => view.world.macros.macros.iter().map(|m| (4, m.id, 0, Some(macro_icon_name(m.icon)), m.name.clone())).collect(),
        };
        let icons: Vec<Option<egui::TextureId>> = entries.iter().map(|e| self.icon(e.3.clone())).collect();
        let mut chosen = None;
        let mut tab = self.picker_tab;
        let closed = Self::framed_window(ctx, "m_win_picker", "Colocar no atalho", screen, |ui| {
            ui.horizontal(|ui| {
                for (i, label) in TABS.iter().enumerate() {
                    if text_button(ui, label, vec2(92.0, 32.0), tab == i, PANEL) {
                        tab = i;
                    }
                }
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("picker_scroll").auto_shrink([false, false]).show(ui, |ui| {
                if entries.is_empty() {
                    ui.label(egui::RichText::new("Nada aqui ainda.").size(12.0).color(Color32::from_gray(160)));
                }
                let cell = vec2(64.0, 70.0);
                let columns = ((ui.available_width() + 6.0) / (cell.x + 6.0)).floor().max(1.0) as usize;
                for (row, chunk) in entries.chunks(columns).enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (col, entry) in chunk.iter().enumerate() {
                            let i = row * columns + col;
                            let (rect, response) = ui.allocate_exact_size(cell, Sense::click());
                            let p = ui.painter();
                            let down = response.is_pointer_button_down_on();
                            p.rect(rect, CornerRadius::same(4), if down { Color32::from_rgb(70, 56, 32) } else { Color32::from_rgb(24, 21, 17) }, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
                            let icon = Rect::from_center_size(pos2(rect.center().x, rect.top() + 22.0), vec2(36.0, 36.0));
                            match icons[i] {
                                Some(texture) => {
                                    p.image(texture, icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                                }
                                None => {
                                    p.rect_filled(icon, CornerRadius::same(3), Color32::from_gray(45));
                                }
                            }
                            let label = p.with_clip_rect(rect.shrink(2.0));
                            label.text(pos2(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_CENTER, short(&entry.4, 11), FontId::proportional(9.5), Color32::from_rgb(230, 220, 200));
                            if response.clicked() {
                                chosen = Some((entry.0, entry.1, entry.2));
                            }
                        }
                    });
                    ui.add_space(6.0);
                }
            });
        });
        self.picker_tab = tab;
        if let Some((kind, id, level)) = chosen {
            self.add_shortcut(view, kind, id, level);
            self.panel = Panel::None;
        } else if closed {
            self.replace_slot = None;
            self.panel = Panel::None;
        }
    }
}

use l2_net::game::packets::{Shortcut, ShortcutKind};

const SHORTCUT_SLOTS_PER_PAGE: i32 = 12;

fn page_shortcuts(world: &World, page: i32) -> std::collections::HashMap<i32, Shortcut> {
    world
        .shortcuts
        .iter()
        .filter(|s| s.slot / SHORTCUT_SLOTS_PER_PAGE == page && s.slot % SHORTCUT_SLOTS_PER_PAGE < SKILL_SLOTS as i32)
        .map(|s| (s.slot % SHORTCUT_SLOTS_PER_PAGE, *s))
        .collect()
}

fn shortcut_command(kind: ShortcutKind, ctrl: bool, shift: bool) -> Option<NetCommand> {
    match kind {
        ShortcutKind::Skill { skill_id, .. } => Some(NetCommand::UseSkill { skill_id, ctrl, shift }),
        ShortcutKind::Item { object_id } => Some(NetCommand::UseItem { object_id, ctrl }),
        ShortcutKind::Action { id } => Some(NetCommand::UseAction { id, ctrl, shift }),
        _ => None,
    }
}

fn shortcut_label(view: &MobileView, kind: ShortcutKind) -> (String, Color32) {
    match kind {
        ShortcutKind::Skill { skill_id, level } => (skill_name(view.tables, skill_id, level), Color32::WHITE),
        ShortcutKind::Item { object_id } => {
            let item = view.world.inventory.items.iter().find(|i| i.object_id == object_id);
            let name = item.map_or_else(|| "Item".to_string(), |i| item_name(view.tables, i.item_id));
            let count = item.filter(|i| i.count > 1).map(|i| format!(" {}", i.count)).unwrap_or_default();
            (format!("{name}{count}"), Color32::from_rgb(180, 230, 180))
        }
        ShortcutKind::Action { id } => (action_name(id), Color32::from_rgb(200, 210, 255)),
        ShortcutKind::Macro { id } => {
            let name = view.world.macros.macros.iter().find(|m| m.id == id).map_or_else(|| format!("Macro {id}"), |m| if m.acronym.is_empty() { m.name.clone() } else { m.acronym.clone() });
            (name, Color32::from_rgb(255, 220, 140))
        }
        ShortcutKind::Recipe { id } => (format!("Receita {id}"), Color32::from_gray(200)),
        ShortcutKind::Other { .. } => ("?".into(), Color32::from_gray(160)),
    }
}

fn action_name(id: i32) -> String {
    match id {
        0 => "Sentar".into(),
        1 => "Andar/Correr".into(),
        2 => "Atacar".into(),
        3 => "Trocar".into(),
        4 => "Próximo alvo".into(),
        5 => "Pegar".into(),
        6 => "Assistir".into(),
        7 => "Convidar".into(),
        8 => "Sair do grupo".into(),
        10 => "Loja".into(),
        12 => "Saudar".into(),
        _ => format!("Ação {id}"),
    }
}

/// Breaks a label into up to `lines` lines of about `width` characters, on spaces when it can.
fn wrap_label(text: &str, width: usize, lines: usize) -> String {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match out.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => out.push(word.chars().take(width).collect()),
        }
    }
    if out.len() > lines {
        out.truncate(lines);
        if let Some(last) = out.last_mut() {
            last.push('…');
        }
    }
    out.join("\n")
}

fn format_time(seconds: i32) -> String {
    if seconds >= 3600 { format!("{}h{:02}", seconds / 3600, seconds / 60 % 60) } else { format!("{}:{:02}", seconds / 60, seconds % 60) }
}

/// The Actions window's (Alt+C) icon of an action, as `ActionName` gives it.
fn action_icon_name(tables: Option<&DatTables>, id: i32) -> Option<String> {
    let action = tables?.actions.iter().find(|a| a.id as i32 == id)?;
    (!action.icon.is_empty()).then(|| action.icon.clone())
}

/// The macro icon the PC client draws for icon number `icon` (1–105; 0 reads as 1).
pub(crate) fn macro_icon_name(icon: u8) -> String {
    match icon.max(1) {
        n @ 1..=7 => format!("L2UI.MacroWnd.Macro_Icon{n}"),
        n => format!("L2UI.MacroWnd.MACRO_ICON{}", n.min(MACRO_ICONS)),
    }
}

pub(crate) const MACRO_ICONS: u8 = 105;

/// The client's own menu icons; the art fills the top left 36 of the 64 pixels.
const MENU_ICON_UV: f32 = 36.0 / 64.0;
const ATTACK_ICON: &str = "icon.action003";
const PICKUP_ICON: &str = "icon.action008";
const TARGET_ICON: &str = "icon.action007_new";

fn skill_icon_name(tables: Option<&DatTables>, id: i32, level: i32) -> Option<String> {
    let tables = tables?;
    let id = u32::try_from(id).ok()?;
    let level = u32::try_from(level).unwrap_or(1);
    tables.skill_icons.get(&(id, level)).or_else(|| tables.skill_icons.get(&(id, 1))).cloned()
}

fn item_icon_name(tables: Option<&DatTables>, item_id: i32) -> Option<String> {
    tables?.item_icons.texture(u32::try_from(item_id).ok()?)
}

/// An icon, or an empty square the same size while it loads.
fn icon_box(ui: &mut egui::Ui, icon: Option<egui::TextureId>, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    match icon {
        Some(texture) => {
            ui.painter().image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            ui.painter().rect_filled(rect, CornerRadius::same(3), Color32::from_gray(40));
        }
    }
}

/// The height of the page the HUD is laid out on, in points.
const HUD_HEIGHT: f32 = 393.0;
/// Height of the page windows are laid out on, in points.
const WINDOW_PAGE_H: f32 = 470.0;
const STATUS_W: f32 = 148.0;
const STATUS_H: f32 = 73.0;
/// The round minimap's radius.
const MAP_R: f32 = 47.0;
/// What used to be the square minimap's side, for windows that open under it.
const MAP_SIZE: f32 = 2.0 * MAP_R + 14.0;

/// The Classic world map of `L2WorldMap.utx`: six 1024-pixel pieces, two across and three down,
/// and where the world falls on them (fitted on the towns drawn on the map).
const WORLD_MAP_TILES: [(&str, f32, f32); 6] = [
    ("L2WorldMap.WORLDMAP2_Classic", 0.0, 0.0),
    ("L2WorldMap.WORLDMAP3_Classic", 1.0, 0.0),
    ("L2WorldMap.WORLDMAP5_Classic", 0.0, 1.0),
    ("L2WorldMap.WORLDMAP6_Classic", 1.0, 1.0),
    ("L2WorldMap.WORLDMAP8_Classic", 0.0, 2.0),
    ("L2WorldMap.WORLDMAP9_Classic", 1.0, 2.0),
];
const WORLD_MAP_TILE_PX: f32 = 1024.0;
const WORLD_MAP_UNITS_PER_PX: f32 = 194.72;
const WORLD_MAP_ORIGIN: (f32, f32) = (-154_045.0, -248_609.0);

/// Where the world map starts (world x, y) and how much of the world it covers.
pub(crate) fn world_map_origin() -> Vec2 {
    vec2(WORLD_MAP_ORIGIN.0, WORLD_MAP_ORIGIN.1)
}

pub(crate) fn world_map_extent() -> Vec2 {
    // The art ends about 1980 x 2610 pixels into the six pieces; past that it is black.
    vec2(1980.0, 2610.0) * WORLD_MAP_UNITS_PER_PX
}

impl MobileHud {
    /// Paints the world map inside a circle of radius `r` around `c`: each map piece clipped to
    /// the circle, so the minimap is round as the phone clients'.
    pub(crate) fn paint_world_map_circle(&mut self, p: &egui::Painter, c: Pos2, r: f32, center: Vec2, scale: f32) {
        let circle: Vec<Pos2> = (0..48).map(|i| {
            let a = i as f32 / 48.0 * std::f32::consts::TAU;
            c + vec2(a.cos(), a.sin()) * r
        }).collect();
        let tile_units = WORLD_MAP_TILE_PX * WORLD_MAP_UNITS_PER_PX;
        for (name, column, row) in WORLD_MAP_TILES {
            let world_min = vec2(WORLD_MAP_ORIGIN.0 + column * tile_units, WORLD_MAP_ORIGIN.1 + row * tile_units);
            let min = c + (world_min - center) * scale;
            let rect = Rect::from_min_size(min, Vec2::splat(tile_units * scale));
            let piece = clip_to_rect(&circle, rect);
            if piece.len() < 3 {
                continue;
            }
            let Some(texture) = self.icon(Some(name.to_string())) else { continue };
            let mut mesh = egui::Mesh::with_texture(texture);
            for point in &piece {
                let uv = pos2((point.x - rect.left()) / rect.width(), (point.y - rect.top()) / rect.height());
                mesh.vertices.push(egui::epaint::Vertex { pos: *point, uv, color: Color32::WHITE });
            }
            for i in 1..piece.len() as u32 - 1 {
                mesh.indices.extend([0, i, i + 1]);
            }
            p.add(mesh);
        }
    }

    /// Paints the world map in `field`, `center` (world x, y) at its middle, `scale` screen
    /// points per world unit.
    pub(crate) fn paint_world_map(&mut self, p: &egui::Painter, field: Rect, center: Vec2, scale: f32) {
        let tile_units = WORLD_MAP_TILE_PX * WORLD_MAP_UNITS_PER_PX;
        for (name, column, row) in WORLD_MAP_TILES {
            let world_min = vec2(WORLD_MAP_ORIGIN.0 + column * tile_units, WORLD_MAP_ORIGIN.1 + row * tile_units);
            let min = field.center() + (world_min - center) * scale;
            let rect = Rect::from_min_size(min, Vec2::splat(tile_units * scale));
            if !rect.intersects(field) {
                continue;
            }
            if let Some(texture) = self.icon(Some(name.to_string())) {
                p.image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
        }
    }
}
const SLOT_R: f32 = 17.0;
const ATTACK_R: f32 = 31.0;
/// How far the numbered page buttons sit from the attack button.
const PAGE_ARC: f32 = 170.0;
const CHAT_W: f32 = 300.0;
const CHAT_H: f32 = 118.0;

/// Where a window is: its default place plus how far it was dragged (kept in egui's memory,
/// so it reopens where it was left), held inside the screen.
fn window_pos(ctx: &egui::Context, id: &str, base: Pos2, size: Vec2, screen: Rect) -> Pos2 {
    let offset: Vec2 = ctx.data(|d| d.get_temp(egui::Id::new((id, "offset")))).unwrap_or_default();
    let min = screen.min;
    let max = (screen.max - size).max(min);
    let pos = (base + offset).clamp(min, max);
    if pos - base != offset {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new((id, "offset")), pos - base));
    }
    pos
}

fn move_window(ctx: &egui::Context, id: &str, delta: Vec2) {
    if delta != Vec2::ZERO {
        ctx.data_mut(|d| *d.get_temp_mut_or_default::<Vec2>(egui::Id::new((id, "offset"))) += delta);
    }
}

fn wheel_center(screen: Rect) -> Pos2 {
    pos2(screen.right() - 4.0 - ATTACK_R, screen.bottom() - 43.0)
}

fn radar_center(screen: Rect) -> Pos2 {
    pos2(screen.right() - 4.0 - MAP_R, screen.top() + 4.0 + MAP_R)
}

/// The ten shortcut slots in two staggered arcs up and left of the attack button, as the
/// phone clients lay them out: the inner five from the left up, then the outer five.
fn wheel_slots(center: Pos2) -> Vec<Pos2> {
    [
        (-131.0, -2.0),
        (-86.0, -34.0),
        (-66.0, -66.0),
        (-34.0, -90.0),
        (0.0, -92.0),
        (-123.0, -42.0),
        (-107.0, -80.0),
        (-76.0, -110.0),
        (-40.0, -128.0),
        (-2.0, -128.0),
    ]
    .iter()
    .map(|(x, y)| center + vec2(*x, *y))
    .collect()
}

/// What a round button shows.
#[derive(Clone, Copy)]
enum RoundFace {
    Text(&'static str),
    Icon(Option<egui::TextureId>),
    Glyph(Glyph),
}

fn round_button(p: &egui::Painter, c: Pos2, r: f32, face: RoundFace, lit: bool, pressed: bool) {
    let fill = if pressed {
        Color32::from_gray(90)
    } else if lit {
        Color32::from_rgb(150, 115, 40)
    } else {
        Color32::from_rgba_premultiplied(24, 26, 34, 225)
    };
    p.circle_filled(c, r, fill);
    match face {
        RoundFace::Text(text) => {
            p.text(c, Align2::CENTER_CENTER, text, FontId::proportional((r * 0.55).clamp(7.5, 12.0)), Color32::WHITE);
        }
        RoundFace::Icon(Some(texture)) => {
            let mut mesh = egui::Mesh::with_texture(texture);
            add_disc(&mut mesh, c, r - 2.0, if pressed { Color32::from_gray(150) } else { Color32::WHITE });
            p.add(mesh);
        }
        RoundFace::Icon(None) => {}
        RoundFace::Glyph(glyph) => draw_glyph(p, glyph, c, r * 0.5, Color32::WHITE),
    }
    p.circle_stroke(c, r - 0.5, Stroke::new(1.2, if lit { Color32::from_rgb(255, 225, 140) } else { Color32::from_rgba_premultiplied(170, 170, 180, 220) }));
}

/// 1234567 as "1,234,567".
fn group_thousands(value: i32) -> String {
    let digits = value.abs().to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if value < 0 { format!("-{out}") } else { out }
}

/// A stack count as the phone clients print it: 99+ past ninety-nine.
/// The shot type of an item (0 soulshot, 1 spiritshot, 2 beast soulshot, 3 beast spiritshot),
/// `None` for anything that is not a shot.
/// The PC's "on" look for a shot or toggle: a gold frame with a light running round it and
/// a gleam sweeping across the icon.
fn active_shine(p: &egui::Painter, rect: Rect, time: f64, round: bool) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) / 2.0;
    let gold = Color32::from_rgba_unmultiplied(255, 205, 80, 230);
    if round {
        p.circle_stroke(c, r + 0.5, Stroke::new(2.0, gold));
    } else {
        p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(2.0, gold), egui::StrokeKind::Inside);
    }
    // A bright comet running round the frame, with a fading tail.
    let turn = (time * 1.6).fract() as f32;
    for k in 0..10 {
        let at = turn - k as f32 * 0.018;
        let point = if round {
            let a = at * std::f32::consts::TAU;
            c + vec2(a.cos(), a.sin()) * (r + 0.5)
        } else {
            let f = at.rem_euclid(1.0) * 4.0;
            let (w, h) = (rect.width() - 2.0, rect.height() - 2.0);
            let m = rect.min + vec2(1.0, 1.0);
            match f as u32 {
                0 => m + vec2(w * f.fract(), 0.0),
                1 => m + vec2(w, h * f.fract()),
                2 => m + vec2(w * (1.0 - f.fract()), h),
                _ => m + vec2(0.0, h * (1.0 - f.fract())),
            }
        };
        let alpha = (235.0 * (1.0 - k as f32 / 10.0)) as u8;
        p.circle_filled(point, 2.2 - k as f32 * 0.15, Color32::from_rgba_unmultiplied(255, 250, 215, alpha));
    }
    // A diagonal gleam across the icon every two seconds.
    let sweep = ((time * 0.5).fract() as f32) * 2.0 - 0.5;
    if (0.0..1.0).contains(&sweep) {
        let clip = p.with_clip_rect(rect.shrink(1.0));
        let x = rect.left() + rect.width() * (sweep * 1.6 - 0.3);
        let band = 0.18 * rect.width();
        let points = vec![
            pos2(x, rect.bottom()),
            pos2(x + band, rect.bottom()),
            pos2(x + band + rect.height() * 0.6, rect.top()),
            pos2(x + rect.height() * 0.6, rect.top()),
        ];
        clip.add(egui::Shape::convex_polygon(points, Color32::from_rgba_unmultiplied(255, 255, 255, 55), Stroke::NONE));
    }
}

fn shot_kind(tables: Option<&DatTables>, item_id: i32) -> Option<i32> {
    let name = item_name(tables, item_id).to_ascii_lowercase();
    if name.contains("beast spiritshot") || name.contains("beast spirit shot") {
        Some(3)
    } else if name.contains("beast soulshot") || name.contains("beast soul shot") {
        Some(2)
    } else if name.contains("spiritshot") || name.contains("spirit shot") {
        Some(1)
    } else if name.contains("soulshot") || name.contains("soul shot") {
        Some(0)
    } else {
        None
    }
}

fn compact_count(count: i32) -> String {
    if count > 99 { "99+".to_string() } else { count.to_string() }
}

/// Clips a convex polygon to a rectangle (Sutherland–Hodgman).
fn clip_to_rect(points: &[Pos2], rect: Rect) -> Vec<Pos2> {
    let mut out = points.to_vec();
    let edges: [(Box<dyn Fn(Pos2) -> bool>, Box<dyn Fn(Pos2, Pos2) -> Pos2>); 4] = [
        (Box::new(move |p: Pos2| p.x >= rect.left()), Box::new(move |a: Pos2, b: Pos2| a + (b - a) * ((rect.left() - a.x) / (b.x - a.x)))),
        (Box::new(move |p: Pos2| p.x <= rect.right()), Box::new(move |a: Pos2, b: Pos2| a + (b - a) * ((rect.right() - a.x) / (b.x - a.x)))),
        (Box::new(move |p: Pos2| p.y >= rect.top()), Box::new(move |a: Pos2, b: Pos2| a + (b - a) * ((rect.top() - a.y) / (b.y - a.y)))),
        (Box::new(move |p: Pos2| p.y <= rect.bottom()), Box::new(move |a: Pos2, b: Pos2| a + (b - a) * ((rect.bottom() - a.y) / (b.y - a.y)))),
    ];
    for (inside, cross) in edges.iter() {
        if out.is_empty() {
            break;
        }
        let input = std::mem::take(&mut out);
        for (i, &current) in input.iter().enumerate() {
            let previous = input[(i + input.len() - 1) % input.len()];
            match (inside(current), inside(previous)) {
                (true, true) => out.push(current),
                (true, false) => {
                    out.push(cross(previous, current));
                    out.push(current);
                }
                (false, true) => out.push(cross(previous, current)),
                (false, false) => {}
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Glyph {
    Close,
    Info,
    Plus,
    Minus,
    Left,
    #[allow(dead_code)]
    Right,
    Bag,
    Book,
    Person,
    Menu,
    LockClosed,
    LockOpen,
}

/// Line drawings, since the font has no icon glyphs.
fn draw_glyph(p: &egui::Painter, glyph: Glyph, c: Pos2, r: f32, color: Color32) {
    let stroke = Stroke::new((r * 0.2).max(2.0), color);
    match glyph {
        Glyph::Close => {
            p.line_segment([c + vec2(-r, -r) * 0.6, c + vec2(r, r) * 0.6], stroke);
            p.line_segment([c + vec2(r, -r) * 0.6, c + vec2(-r, r) * 0.6], stroke);
        }
        Glyph::Info => {
            p.circle_filled(c - vec2(0.0, r * 0.55), r * 0.14, color);
            p.line_segment([c - vec2(0.0, r * 0.2), c + vec2(0.0, r * 0.65)], stroke);
        }
        Glyph::Plus => {
            p.line_segment([c - vec2(r * 0.55, 0.0), c + vec2(r * 0.55, 0.0)], stroke);
            p.line_segment([c - vec2(0.0, r * 0.55), c + vec2(0.0, r * 0.55)], stroke);
        }
        Glyph::Minus => {
            p.line_segment([c - vec2(r * 0.55, 0.0), c + vec2(r * 0.55, 0.0)], stroke);
        }
        Glyph::Left | Glyph::Right => {
            let s = if glyph == Glyph::Left { -1.0 } else { 1.0 };
            p.add(egui::Shape::convex_polygon(vec![c + vec2(s * r * 0.5, 0.0), c + vec2(-s * r * 0.35, -r * 0.55), c + vec2(-s * r * 0.35, r * 0.55)], color, Stroke::NONE));
        }
        Glyph::Bag => {
            let body = Rect::from_center_size(c + vec2(0.0, r * 0.25), vec2(r * 1.5, r * 1.15));
            p.rect_stroke(body, CornerRadius::same(3), Stroke::new(2.0, color), egui::StrokeKind::Middle);
            p.circle_stroke(c - vec2(0.0, r * 0.45), r * 0.38, Stroke::new(2.0, color));
        }
        Glyph::Book => {
            let thin = Stroke::new(2.0, color);
            p.line_segment([c + vec2(0.0, -r * 0.6), c + vec2(0.0, r * 0.7)], thin);
            for s in [-1.0, 1.0] {
                p.line_segment([c + vec2(0.0, -r * 0.6), c + vec2(s * r * 0.9, -r * 0.75)], thin);
                p.line_segment([c + vec2(s * r * 0.9, -r * 0.75), c + vec2(s * r * 0.9, r * 0.55)], thin);
                p.line_segment([c + vec2(s * r * 0.9, r * 0.55), c + vec2(0.0, r * 0.7)], thin);
            }
        }
        Glyph::Person => {
            p.circle_stroke(c - vec2(0.0, r * 0.45), r * 0.36, Stroke::new(2.0, color));
            let shoulders = egui::epaint::CubicBezierShape::from_points_stroke(
                [c + vec2(-r * 0.85, r * 0.8), c + vec2(-r * 0.8, -r * 0.05), c + vec2(r * 0.8, -r * 0.05), c + vec2(r * 0.85, r * 0.8)],
                false,
                Color32::TRANSPARENT,
                Stroke::new(2.0, color),
            );
            p.add(shoulders);
        }
        Glyph::Menu => {
            for k in [-0.5, 0.0, 0.5] {
                p.line_segment([c + vec2(-r * 0.75, r * k), c + vec2(r * 0.75, r * k)], Stroke::new(2.0, color));
            }
        }
        Glyph::LockClosed | Glyph::LockOpen => {
            let body = Rect::from_center_size(c + vec2(0.0, r * 0.35), vec2(r * 1.6, r * 1.2));
            p.rect_filled(body, CornerRadius::same(2), color);
            // The shackle, an arch over the body; open, it lifts and swings to the right.
            let (lift, shift) = if glyph == Glyph::LockOpen { (r * 0.35, r * 0.55) } else { (0.0, 0.0) };
            let base = body.top() - lift;
            let arch_r = r * 0.55;
            let centre = pos2(c.x + shift, base);
            let points: Vec<Pos2> = (0..=12).map(|k| {
                let a = std::f32::consts::PI * k as f32 / 12.0;
                centre + vec2(-arch_r * a.cos(), -arch_r * a.sin() * 1.2)
            }).collect();
            let stroke = Stroke::new(r * 0.28, color);
            p.add(egui::Shape::line(points, stroke));
            p.line_segment([pos2(centre.x - arch_r, base), pos2(centre.x - arch_r, body.top() + 1.0)], stroke);
            if glyph == Glyph::LockClosed {
                p.line_segment([pos2(centre.x + arch_r, base), pos2(centre.x + arch_r, body.top() + 1.0)], stroke);
            }
        }
    }
}

/// The panel look: dark fill, a thin gold border and gold corner brackets.
fn gold_frame(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, CornerRadius::same(4), Color32::from_rgba_premultiplied(14, 12, 10, 215));
    gold_outline(p, rect);
}

// Shared window trim. Keep touch targets larger than the decorative elements.
fn window_trim(p: &egui::Painter, rect: Rect) {
    for (inset, color) in [
        (0.0, Color32::from_rgb(6, 9, 14)),
        (1.0, Color32::from_rgb(152, 137, 104)),
        (2.0, Color32::from_rgb(65, 67, 67)),
        (4.0, Color32::from_rgb(77, 87, 98)),
        (5.0, Color32::from_rgb(7, 13, 20)),
    ] {
        p.rect_stroke(rect.shrink(inset), CornerRadius::same(2), Stroke::new(1.0, color), egui::StrokeKind::Inside);
    }
    for c in [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()] {
        let point = c + vec2((rect.center().x - c.x).signum(), (rect.center().y - c.y).signum()) * 3.5;
        p.circle_filled(point, 2.5, Color32::from_rgb(66, 55, 38));
        p.circle_filled(point, 1.5, GOLD);
    }
}

fn window_caption(ui: &egui::Ui, bar: Rect, title: &str) {
    let p = ui.painter();
    let strip = Rect::from_min_max(bar.min, pos2(ui.max_rect().right(), bar.bottom()));
    let mut mesh = egui::Mesh::default();
    for (at, color) in [(0.0, Color32::from_rgb(48, 66, 83)), (0.48, Color32::from_rgb(30, 45, 61)), (1.0, Color32::from_rgb(13, 23, 35))] {
        let y = strip.top() + strip.height() * at;
        for x in [strip.left(), strip.right()] {
            mesh.vertices.push(egui::epaint::Vertex { pos: pos2(x, y), uv: egui::epaint::WHITE_UV, color });
        }
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5]);
    p.add(mesh);
    p.line_segment([strip.left_top(), strip.right_top()], Stroke::new(1.0, Color32::from_rgb(103, 119, 133)));
    p.line_segment([strip.left_bottom(), strip.right_bottom()], Stroke::new(1.0, EDGE));
    let font = FontId::proportional(16.0);
    let w = p.layout_no_wrap(title.to_owned(), font.clone(), GOLD).size().x;
    let center = pos2(strip.center().x.min(bar.right() - w * 0.5).max(bar.left() + w * 0.5), bar.center().y);
    let p = p.with_clip_rect(bar);
    p.text(center + vec2(1.0, 1.0), Align2::CENTER_CENTER, title, font.clone(), Color32::BLACK);
    p.text(center, Align2::CENTER_CENTER, title, font, Color32::from_rgb(239, 224, 189));
}

fn gold_outline(p: &egui::Painter, rect: Rect) {
    p.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, Color32::from_rgb(120, 98, 60)), egui::StrokeKind::Inside);
    let gold = Stroke::new(2.0, Color32::from_rgb(214, 180, 110));
    let l = 10.0;
    for (corner, dx, dy) in [(rect.left_top(), 1.0, 1.0), (rect.right_top(), -1.0, 1.0), (rect.left_bottom(), 1.0, -1.0), (rect.right_bottom(), -1.0, -1.0)] {
        let c = corner + vec2(dx * 2.0, dy * 2.0);
        p.line_segment([c, c + vec2(dx * l, 0.0)], gold);
        p.line_segment([c, c + vec2(0.0, dy * l)], gold);
        p.circle_filled(c + vec2(dx * 2.5, dy * 2.5), 1.5, Color32::from_rgb(214, 180, 110));
    }
}

/// A square framed button at a fixed place (the target's i and ×, the map's + and −).
fn square_button(ui: &mut egui::Ui, rect: Rect, glyph: Glyph, on: bool, id: egui::Id) -> egui::Response {
    let response = ui.interact(rect, id, Sense::click());
    paint_square(ui.painter(), rect, glyph, on || response.is_pointer_button_down_on());
    response
}

fn paint_square(p: &egui::Painter, rect: Rect, glyph: Glyph, lit: bool) {
    let fill = match (glyph, lit) {
        (Glyph::Close, true) => Color32::from_rgb(150, 45, 35),
        (Glyph::Close, false) => Color32::from_rgb(105, 32, 26),
        (_, true) => Color32::from_rgb(80, 64, 36),
        (_, false) => Color32::from_rgba_premultiplied(22, 19, 14, 230),
    };
    p.rect(rect, CornerRadius::same(4), fill, Stroke::new(1.5, Color32::from_rgb(190, 160, 100)), egui::StrokeKind::Inside);
    draw_glyph(p, glyph, rect.center(), rect.width().min(rect.height()) * 0.38, Color32::WHITE);
}

fn glyph_button(ui: &mut egui::Ui, glyph: Glyph, size: Vec2) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    paint_square(ui.painter(), rect, glyph, response.is_pointer_button_down_on());
    response.clicked()
}

/// A button with a client icon on the left and its label beside it.
fn text_button(ui: &mut egui::Ui, label: &str, size: Vec2, on: bool, fill: Color32) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let pressed = response.is_pointer_button_down_on();
    let p = ui.painter();
    let fill = if on { Color32::from_rgb(150, 115, 50) } else if pressed { Color32::from_rgb(80, 64, 36) } else { fill };
    p.rect(rect, CornerRadius::same(5), fill, Stroke::new(1.5, if on { Color32::from_rgb(255, 225, 150) } else { EDGE }), egui::StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(13.0), if on { Color32::BLACK } else { Color32::from_rgb(240, 230, 210) });
    response.clicked()
}

/// A textured disc, for round skill icons.
fn add_disc(mesh: &mut egui::Mesh, center: Pos2, radius: f32, tint: Color32) {
    const SEGMENTS: u32 = 28;
    let base = mesh.vertices.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex { pos: center, uv: pos2(0.5, 0.5), color: tint });
    for i in 0..=SEGMENTS {
        let a = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let (sin, cos) = a.sin_cos();
        mesh.vertices.push(egui::epaint::Vertex { pos: center + vec2(cos, sin) * radius, uv: pos2(0.5 + cos * 0.5, 0.5 + sin * 0.5), color: tint });
    }
    for i in 0..SEGMENTS {
        mesh.indices.extend([base, base + 1 + i, base + 2 + i]);
    }
}

fn outlined_text(p: &egui::Painter, at: Pos2, align: Align2, text: &str, size: f32) {
    for d in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, -1.0)] {
        p.text(at + d, align, text, FontId::proportional(size), Color32::BLACK);
    }
    p.text(at, align, text, FontId::proportional(size), Color32::WHITE);
}

/// Chat colours by channel, close to the PC client's.
fn chat_color(line: &ChatLine) -> Color32 {
    if let Some(rgb) = line.color {
        return Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    }
    if line.system.is_some() || line.sender.is_empty() {
        return Color32::from_rgb(200, 210, 170);
    }
    match line.kind {
        1 => Color32::from_rgb(255, 150, 60),
        2 => Color32::from_rgb(230, 120, 230),
        3 => Color32::from_rgb(110, 230, 110),
        4 => Color32::from_rgb(130, 180, 255),
        8 => Color32::from_rgb(240, 150, 190),
        9 => Color32::from_rgb(120, 230, 180),
        10 | 18 => Color32::from_rgb(110, 220, 240),
        _ => Color32::from_rgb(240, 236, 225),
    }
}

fn draw_bar(p: &egui::Painter, r: Rect, value: Option<(i32, i32)>, color: Color32, label: &str) {
    p.rect_filled(r, CornerRadius::same(2), Color32::from_gray(28));
    let fraction = value.filter(|(_, max)| *max > 0).map_or(0.0, |(cur, max)| (cur as f32 / max as f32).clamp(0.0, 1.0));
    p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * fraction, r.height())), CornerRadius::same(2), color);
    if !label.is_empty() {
        let text = value.map_or(label.to_string(), |(cur, max)| format!("{label} {cur}/{max}"));
        p.text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(8.5), Color32::WHITE);
    }
}




fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

/// The PC's slash commands that go to the server as `RequestUserCommand`.
fn user_command(text: &str) -> Option<i32> {
    let word = text.strip_prefix('/')?.split_whitespace().next()?.to_ascii_lowercase();
    Some(match word.as_str() {
        "loc" => 0,
        "unstuck" | "escape" => 52,
        "mount" => 61,
        "dismount" => 62,
        "time" => 77,
        "partyinfo" => 81,
        "attackwarlist" => 88,
        "underattacklist" => 89,
        "warlist" => 90,
        "clanpenalty" => 100,
        "olympiadstat" => 109,
        "instancezone" => 114,
        _ => return None,
    })
}

fn chat_text(line: &ChatLine) -> Option<String> {
    if line.text.trim().is_empty() {
        return None;
    }
    Some(if line.sender.is_empty() { line.text.clone() } else { format!("{}: {}", line.sender, line.text) })
}

pub fn entity_name(entity: &Entity, tables: Option<&DatTables>) -> String {
    if !entity.name.is_empty() {
        return entity.name.clone();
    }
    match &entity.kind {
        EntityKind::Npc { npc_id, .. } => u32::try_from(*npc_id).ok().and_then(|id| tables?.npcname.get(&id)).map(|n| n.name.clone()).unwrap_or_else(|| format!("NPC {npc_id}")),
        EntityKind::Item { item_id, .. } => item_name(tables, *item_id),
        EntityKind::Player { .. } => String::new(),
    }
}

impl MobileHud {
    /// The PC's "?" beside the target: what the client knows of the creature, its race,
    /// strengths and weaknesses, and a boss's story, all from the passive skills its npcgrp
    /// lists.
    fn target_info_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(target) = view.world.target.and_then(|id| view.world.entity(id)) else {
            self.target_info = false;
            return;
        };
        let name = entity_name(target, view.tables);
        let level = if target.level > 0 {
            Some(target.level)
        } else {
            view.world.target_color.zip(view.world.me.as_ref()).map(|(difference, me)| me.level - i32::from(difference))
        };
        let npc_id = match target.kind {
            EntityKind::Npc { npc_id, .. } => u32::try_from(npc_id).ok(),
            _ => None,
        };
        let title = if target.title.is_empty() {
            npc_id.and_then(|id| view.tables?.npcname.get(&id)).map(|n| n.title.clone()).unwrap_or_default()
        } else {
            target.title.clone()
        };
        let passives: Vec<(u32, u32)> = npc_id
            .and_then(|id| view.tables?.npcgrp.get(id))
            .map(|npc| npc.skills.chunks(2).filter_map(|pair| (pair.len() == 2 && pair[0] != 0).then(|| (pair[0], pair[1].max(1)))).collect())
            .unwrap_or_default();
        let entries: Vec<(Option<String>, String, String)> = passives
            .iter()
            .filter_map(|&(id, lv)| {
                let tables = view.tables?;
                let skill = tables.skillname.get(&(id, lv)).or_else(|| tables.skillname.get(&(id, 1)))?;
                Some((skill_icon_name(view.tables, id as i32, lv as i32), skill.name.clone(), windows::strip_desc(&skill.description)))
            })
            .collect();
        let icons: Vec<Option<egui::TextureId>> = entries.iter().map(|(icon, _, _)| self.icon(icon.clone())).collect();
        let closed = Self::framed_window(ctx, "m_win_tinfo", "Informações do alvo", screen, |ui| {
            ui.label(egui::RichText::new(&name).size(16.0).color(GOLD));
            let mut line = Vec::new();
            if let Some(level) = level {
                line.push(format!("Nível {level}"));
            }
            if !title.is_empty() {
                line.push(title.clone());
            }
            if let Some((hp, max)) = target.hp.filter(|(_, max)| *max > 0) {
                line.push(format!("HP {:.0}%", hp as f32 / max as f32 * 100.0));
            }
            ui.label(egui::RichText::new(line.join("   ·   ")).size(12.0).color(Color32::from_gray(200)));
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                if entries.is_empty() {
                    ui.label(egui::RichText::new("O cliente não tem informações sobre este alvo.").size(12.0).color(Color32::from_gray(160)));
                }
                for ((_, skill, description), icon) in entries.iter().zip(&icons) {
                    ui.horizontal_top(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                        match icon {
                            Some(texture) => {
                                ui.painter().image(*texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                            }
                            None => {
                                ui.painter().rect_filled(rect, CornerRadius::same(3), Color32::from_gray(40));
                            }
                        }
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(skill).size(13.0).color(Color32::from_rgb(240, 225, 190)));
                            if !description.is_empty() {
                                ui.label(egui::RichText::new(description).size(11.0).color(Color32::from_gray(185)));
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        });
        if closed {
            self.target_info = false;
        }
    }

    /// Trocar / Remover / Cancelar beside a held wheel slot.
    fn slot_menu_popup(&mut self, ctx: &egui::Context, screen: Rect) {
        let Some((slot, at)) = self.slot_menu else { return };
        let size = vec2(130.0, 3.0 * 38.0 + 8.0);
        let pos = pos2((at.x - size.x - 30.0).max(screen.left() + 4.0), (at.y - size.y / 2.0).clamp(screen.top() + 4.0, screen.bottom() - size.y - 4.0));
        let mut close = false;
        egui::Area::new(egui::Id::new("m_slot_menu")).fixed_pos(pos).order(egui::Order::Tooltip).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::from_rgba_unmultiplied(14, 12, 10, 240));
            gold_outline(ui.painter(), rect);
            for (i, label) in ["Trocar", "Remover", "Cancelar"].into_iter().enumerate() {
                let button = Rect::from_min_size(rect.min + vec2(6.0, 4.0 + i as f32 * 38.0), vec2(size.x - 12.0, 34.0));
                let response = ui.interact(button, egui::Id::new(("m_slot_menu", i)), Sense::click());
                let fill = if response.is_pointer_button_down_on() { Color32::from_rgb(80, 64, 36) } else { Color32::from_rgb(34, 28, 20) };
                ui.painter().rect(button, CornerRadius::same(4), fill, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
                ui.painter().text(button.center(), Align2::CENTER_CENTER, label, FontId::proportional(14.0), Color32::WHITE);
                if response.clicked() {
                    close = true;
                    match i {
                        0 => {
                            self.replace_slot = Some(slot);
                            self.open_panel(Panel::Picker);
                        }
                        1 => self.pending.push(HudOut::Net(NetCommand::ShortcutDel { slot: self.page * SHORTCUT_SLOTS_PER_PAGE + slot })),
                        _ => {}
                    }
                }
            }
        });
        if close {
            self.slot_menu = None;
        }
    }

    /// The PC's casting bar under the character: the skill's name and how much of the cast is
    /// left, from the server's gauge (or the cast itself when no gauge came).
    fn cast_bar(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let now = std::time::Instant::now();
        let me = view.world.me.as_ref();
        let cast = me.and_then(|me| me.casting.as_ref()).filter(|c| c.hit_time > 0);
        let (total, left) = if let Some(gauge) = view.world.gauge.as_ref() {
            (gauge.setup.max_time.max(gauge.setup.time).max(1), gauge.remaining(now))
        } else if let Some(cast) = cast {
            let elapsed = now.saturating_duration_since(cast.started).as_millis() as i32;
            (cast.hit_time, (cast.hit_time - elapsed).max(0))
        } else {
            return;
        };
        if left <= 0 {
            return;
        }
        let name = cast.map(|c| skill_name(view.tables, c.skill_id, c.skill_level)).unwrap_or_default();
        let size = vec2(180.0, 16.0);
        let pos = pos2(screen.center().x - size.x / 2.0, screen.top() + screen.height() * 0.64);
        egui::Area::new(egui::Id::new("m_castbar")).fixed_pos(pos).order(egui::Order::Middle).interactable(false).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(size.x, size.y + 13.0), Sense::hover());
            let bar = Rect::from_min_size(pos2(rect.left(), rect.top() + 13.0), size);
            let p = ui.painter();
            if !name.is_empty() {
                outlined_text(p, pos2(rect.center().x, rect.top() + 11.0), Align2::CENTER_BOTTOM, &name, 9.5);
            }
            p.rect(bar, CornerRadius::same(3), Color32::from_rgba_unmultiplied(0, 0, 0, 190), Stroke::new(1.0, Color32::from_rgb(120, 105, 70)), egui::StrokeKind::Inside);
            let done = 1.0 - left as f32 / total as f32;
            let fill = Rect::from_min_size(bar.min + vec2(2.0, 2.0), vec2((bar.width() - 4.0) * done, bar.height() - 4.0));
            p.rect_filled(fill, CornerRadius::same(2), Color32::from_rgb(60, 120, 220));
            p.rect_filled(Rect::from_min_size(fill.min, vec2(fill.width(), fill.height() / 2.0)), CornerRadius::same(2), Color32::from_rgba_unmultiplied(255, 255, 255, 40));
            p.text(bar.center(), Align2::CENTER_CENTER, format!("{:.1}s", left as f32 / 1000.0), FontId::proportional(9.0), Color32::WHITE);
        });
        ctx.request_repaint();
    }

    /// The PC's system message box: what was used, gained, hit, above the chat.
    fn system_messages(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        if self.layout.hide_system_box {
            return;
        }
        let lines: Vec<String> = view
            .chat
            .iter()
            .rev()
            .filter(|line| line.kind == killer_world::chat::CHAT_SYSTEM)
            .filter_map(|line| chat_text(line))
            .take(4)
            .collect();
        let line_h = 11.0;
        let height = 6.0 + 4.0 * line_h;
        let pos = pos2(4.0, screen.bottom() - CHAT_H - 4.0 - 3.0 - height);
        let alpha = self.layout.place(Elem::Chat).alpha;
        egui::Area::new(egui::Id::new("m_sysmsg")).fixed_pos(pos).order(egui::Order::Middle).interactable(false).show(ctx, |ui| {
            ui.multiply_opacity(alpha);
            let (rect, _) = ui.allocate_exact_size(vec2(CHAT_W, height), Sense::hover());
            let p = ui.painter().with_clip_rect(rect);
            p.rect_filled(rect, CornerRadius::same(2), Color32::from_rgba_premultiplied(0, 0, 0, 120));
            p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0, Color32::from_rgba_premultiplied(90, 90, 100, 160)), egui::StrokeKind::Inside);
            for (i, line) in lines.iter().rev().enumerate() {
                p.text(rect.min + vec2(5.0, 3.0 + i as f32 * line_h), Align2::LEFT_TOP, short(line, 58), FontId::proportional(9.5), Color32::from_rgb(176, 196, 222));
            }
        });
    }

    /// The PC's exit question: OK leaves the game, Cancelar keeps playing.
    fn quit_confirmation(&mut self, ctx: &egui::Context, screen: Rect) {
        if !self.confirm_quit {
            return;
        }
        let size = vec2(320.0, 130.0);
        egui::Area::new(egui::Id::new("m_quit")).fixed_pos(screen.center() - size / 2.0).order(egui::Order::Tooltip).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::from_rgba_unmultiplied(14, 12, 10, 245));
            gold_outline(ui.painter(), rect);
            ui.painter().text(pos2(rect.center().x, rect.top() + 34.0), Align2::CENTER_CENTER, "Tem certeza que quer sair do jogo?", FontId::proportional(15.0), Color32::from_rgb(240, 230, 210));
            let ok = Rect::from_min_size(pos2(rect.left() + 24.0, rect.bottom() - 54.0), vec2(126.0, 38.0));
            let cancel = Rect::from_min_size(pos2(rect.right() - 150.0, rect.bottom() - 54.0), vec2(126.0, 38.0));
            for (button, label, fill, id) in [(ok, "OK", Color32::from_rgb(110, 34, 28), "m_quit_ok"), (cancel, "Cancelar", Color32::from_rgb(34, 28, 20), "m_quit_cancel")] {
                let response = ui.interact(button, egui::Id::new(id), Sense::click());
                ui.painter().rect(button, CornerRadius::same(4), if response.is_pointer_button_down_on() { Color32::from_rgb(80, 64, 36) } else { fill }, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
                ui.painter().text(button.center(), Align2::CENTER_CENTER, label, FontId::proportional(14.0), Color32::WHITE);
                if response.clicked() {
                    self.confirm_quit = false;
                    if id == "m_quit_ok" && self.fighting {
                        self.toast(ui.ctx(), "Você não pode sair durante a batalha.");
                    } else if id == "m_quit_ok" {
                        self.pending.push(HudOut::Quit);
                    }
                }
            }
        });
    }

    /// "Você morreu": where to go back, as the PC's restart window offers it.
    fn death_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(death) = view.world.death.as_ref() else { return };
        if !view.world.me.as_ref().is_some_and(|me| me.dead && me.object_id == death.object_id) {
            return;
        }
        let mut options = vec![("Voltar para a vila", 0)];
        if death.to_hideout {
            options.push(("Ir para o clan hall", 1));
        }
        if death.to_castle {
            options.push(("Ir para o castelo", 2));
        }
        if death.to_siege_hq {
            options.push(("Ir para o acampamento", 4));
        }
        if death.to_fixed_spot {
            options.push(("Reviver aqui", 5));
        }
        let size = vec2(300.0, 70.0 + options.len() as f32 * 46.0);
        egui::Area::new(egui::Id::new("m_death")).fixed_pos(screen.center() - size / 2.0).order(egui::Order::Foreground).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::from_rgba_unmultiplied(14, 10, 10, 240));
            gold_outline(ui.painter(), rect);
            ui.painter().text(pos2(rect.center().x, rect.top() + 26.0), Align2::CENTER_CENTER, "Você morreu.", FontId::proportional(18.0), Color32::from_rgb(230, 90, 80));
            for (i, (label, point)) in options.iter().enumerate() {
                let button = Rect::from_min_size(pos2(rect.left() + 20.0, rect.top() + 52.0 + i as f32 * 46.0), vec2(size.x - 40.0, 38.0));
                let response = ui.interact(button, egui::Id::new(("m_death", i)), Sense::click());
                let fill = if response.is_pointer_button_down_on() { Color32::from_rgb(80, 64, 36) } else { Color32::from_rgb(34, 28, 20) };
                ui.painter().rect(button, CornerRadius::same(4), fill, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
                ui.painter().text(button.center(), Align2::CENTER_CENTER, *label, FontId::proportional(14.0), Color32::from_rgb(240, 230, 210));
                if response.clicked() {
                    self.pending.push(HudOut::Net(NetCommand::RestartPoint { point: *point }));
                }
            }
        });
    }

    /// Names over heads, as the PC client draws them: the NPC's title above its name, players
    /// in white, the target's name in gold over a ring at its feet.
    fn name_tags(&mut self, ctx: &egui::Context, view: &MobileView) {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("m_names")));
        let target = view.world.target;
        let me_id = view.world.me.as_ref().map(|me| me.object_id);
        let fighting = view.world.me.as_ref().is_some_and(|me| me.in_combat || me.casting.is_some());
        // The PC's mouse-over: while a finger rests on a creature (not on a button), its name
        // gets the two marks, so you know a tap there selects it rather than walks.
        let finger = ctx.input(|i| if i.pointer.primary_down() { i.pointer.interact_pos() } else { None }).filter(|_| !ctx.is_pointer_over_egui());
        let under_finger = finger.and_then(|at| {
            view.anchors
                .iter()
                .filter(|anchor| Some(anchor.object_id) != me_id)
                .filter(|anchor| view.world.entity(anchor.object_id).is_some_and(|e| !matches!(e.kind, EntityKind::Item { .. })))
                .map(|anchor| (anchor.object_id, distance_to_segment(at, anchor.feet, anchor.head)))
                .filter(|(_, d)| *d < 36.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(id, _)| id)
        });
        for anchor in &view.anchors {
            let Some(entity) = view.world.entity(anchor.object_id) else { continue };
            if matches!(entity.kind, EntityKind::Item { .. }) {
                continue;
            }
            let selected = target == Some(anchor.object_id);
            if selected && anchor.ring.len() > 2 {
                let color = if matches!(entity.kind, EntityKind::Npc { attackable: true, .. }) { Color32::from_rgb(230, 70, 50) } else { Color32::from_rgb(90, 160, 255) };
                let mut ring = anchor.ring.clone();
                ring.push(ring[0]);
                painter.add(egui::Shape::line(ring.clone(), Stroke::new(4.0, Color32::from_black_alpha(120))));
                painter.add(egui::Shape::line(ring, Stroke::new(2.0, color)));
            }
            let name = entity_name(entity, view.tables);
            // The client's own title ("Raid Boss", "Raid Fighter"...) in its own colour, as the
            // PC draws it; otherwise whatever title the server sent.
            // A title the server sends (custom NPCs: "Scheme Buffer", "GM Shop") wins over the
            // client's one for the borrowed look, as on the PC.
            let client_title = match &entity.kind {
                EntityKind::Npc { npc_id, .. } if entity.title.is_empty() => u32::try_from(*npc_id).ok().and_then(|id| view.tables?.npcname.get(&id)).filter(|n| !n.title.is_empty()),
                _ => None,
            };
            let (title, client_color) = match client_title {
                Some(n) => (n.title.clone(), Some(Color32::from_rgb(n.color[2], n.color[1], n.color[0]))),
                None => (entity.title.clone(), None),
            };
            let color = if selected { Color32::from_rgb(255, 220, 90) } else { name_color(entity) };
            let grow = (self.k * 0.5).max(1.0);
            let font = FontId::proportional(if selected { 13.5 } else { 12.0 } * grow);
            let mut at = anchor.head;
            let galley = painter.layout_no_wrap(name, font.clone(), color);
            let rect = Rect::from_center_size(at - vec2(0.0, galley.size().y / 2.0), galley.size());
            for d in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, -1.0)] {
                painter.galley_with_override_text_color(rect.min + d, galley.clone(), Color32::BLACK);
            }
            painter.galley(rect.min, galley.clone(), color);
            // The PC's marks beside the name: gold under the finger (the mouse-over), blue on
            // the target, red on the target while you fight it.
            let mark = if selected {
                Some(if fighting { Color32::from_rgb(235, 60, 50) } else { Color32::from_rgb(70, 150, 255) })
            } else if under_finger == Some(anchor.object_id) {
                Some(Color32::from_rgb(255, 220, 90))
            } else {
                None
            };
            if let Some(mark) = mark {
                for x in [rect.left() - 9.0 * grow, rect.right() + 9.0 * grow] {
                    let dot = pos2(x, rect.center().y);
                    painter.circle_filled(dot, 4.8 * grow, Color32::BLACK);
                    painter.circle_filled(dot, 3.5 * grow, mark);
                }
            }
            at.y = rect.top();
            if !title.is_empty() {
                let title_color = match (client_color, &entity.kind) {
                    (Some(color), _) => color,
                    (None, EntityKind::Npc { .. }) => Color32::from_rgb(170, 220, 255),
                    _ => Color32::from_rgb(255, 230, 140),
                };
                let galley = painter.layout_no_wrap(title, FontId::proportional(11.0 * grow), title_color);
                let rect = Rect::from_center_size(at - vec2(0.0, galley.size().y / 2.0 + 1.0), galley.size());
                for d in [vec2(1.0, 1.0), vec2(-1.0, -1.0)] {
                    painter.galley_with_override_text_color(rect.min + d, galley.clone(), Color32::BLACK);
                }
                painter.galley(rect.min, galley, title_color);
            }
        }
    }
}

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(p)
}

/// The PC's level colour of a monster in the target window, from the server's level difference
/// (your level minus its): dark blue far below you, light blue a bit below, white about even,
/// yellow a bit above, red far above.
fn level_color(difference: i16) -> Color32 {
    match difference {
        6.. => Color32::from_rgb(60, 90, 255),
        3..=5 => Color32::from_rgb(120, 200, 255),
        -2..=2 => Color32::WHITE,
        -5..=-3 => Color32::from_rgb(255, 230, 90),
        _ => Color32::from_rgb(255, 60, 50),
    }
}

fn name_color(entity: &Entity) -> Color32 {
    match entity.kind {
        // Monsters' names over their heads are white, as on the PC; their level colour shows in
        // the target window.
        EntityKind::Npc { attackable: true, .. } => Color32::WHITE,
        EntityKind::Npc { .. } => Color32::from_rgb(160, 230, 170),
        _ => Color32::WHITE,
    }
}

fn item_name(tables: Option<&DatTables>, item_id: i32) -> String {
    u32::try_from(item_id).ok().and_then(|id| tables?.itemname.get(&id)).map(|n| n.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Item {item_id}"))
}

fn skill_name(tables: Option<&DatTables>, id: i32, level: i32) -> String {
    let tables = tables;
    let lookup = |level: i32| tables.and_then(|t| t.skillname.get(&(id as u32, level as u32))).map(|s| s.name.clone()).filter(|n| !n.is_empty());
    lookup(level).or_else(|| lookup(1)).unwrap_or_else(|| format!("Skill {id}"))
}

const NEAREST_RANGE: f32 = 1200.0;

pub fn nearest(world: &World, wanted: impl Fn(&Entity) -> bool) -> Option<i32> {
    let me = world.me.as_ref()?;
    world
        .entities
        .values()
        // Only what is around, as the PC's /nexttarget: nothing from the next zone over.
        .filter(|e| e.object_id != me.object_id && e.position.distance(me.position) <= NEAREST_RANGE && wanted(e))
        .min_by(|a, b| a.position.distance_squared(me.position).total_cmp(&b.position.distance_squared(me.position)))
        .map(|e| e.object_id)
}

/// Whether the character is in combat stance (the server's AutoAttackStart, which lasts until
/// some seconds after the last blow given or taken).
pub fn in_battle(world: &World) -> bool {
    world.me.as_ref().and_then(|me| world.entity(me.object_id)).is_some_and(|e| e.in_combat)
}

/// The nearest living attackable NPC that isn't the current target, so repeated taps cycle.
pub fn next_target(world: &World) -> Option<i32> {
    let current = world.target;
    // Never the current target again: a second Action on it would attack.
    nearest(world, |e| matches!(e.kind, EntityKind::Npc { attackable: true, npc_id, .. } if hunted_npc(npc_id)) && !e.dead && Some(e.object_id) != current)
}

/// Whether the target button may pick this NPC: monsters only. Servers often flag town NPCs
/// as attackable too, so the id decides: monsters sit in 18000–29999, town and custom NPCs
/// from 30000 up; raid and grand bosses (25xxx, 29xxx) are left for the player to pick.
fn hunted_npc(npc_id: i32) -> bool {
    (18000..30000).contains(&npc_id) && !(25000..26000).contains(&npc_id) && !(29000..30000).contains(&npc_id)
}

#[cfg(test)]
mod paint_tests {
    use super::*;

    #[test]
    fn a_tap_on_the_chat_line_opens_the_chat_on_a_one_point_per_pixel_phone() {
        let ctx = egui::Context::default();
        let world = World::default();
        let mut hud = MobileHud::default();
        let screen = vec2(2400.0, 1080.0);
        let k = screen.y / HUD_HEIGHT;
        // The input line, on the page, then on the real screen.
        let line = pos2(4.0 + 40.0, HUD_HEIGHT - 4.0 - 7.0) * k;
        let frames: Vec<Vec<egui::Event>> = vec![
            vec![],
            vec![],
            vec![egui::Event::PointerMoved(line), egui::Event::PointerButton { pos: line, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }],
            vec![egui::Event::PointerButton { pos: line, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }],
            vec![],
        ];
        for events in frames {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), events, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                let view = MobileView { world: &world, tables: None, chat: Vec::new(), client_root: std::path::Path::new("/nonexistent"), anchors: Vec::new() };
                hud.paint(ui.ctx(), &view);
            });
            output.textures_delta.clear();
        }
        assert!(hud.chat_open, "the chat line did not open the chat");
        assert!(ctx.layer_id_at(line).is_some(), "the touch would go to the game");
    }

    /// Where a text is drawn in the last frame's shapes.
    fn text_at(shapes: &[egui::epaint::ClippedShape], wanted: &str) -> Option<Pos2> {
        fn walk(shape: &egui::Shape, wanted: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(text) if text.galley.job.text == wanted => Some(text.visual_bounding_rect().center()),
                egui::Shape::Vec(list) => list.iter().find_map(|s| walk(s, wanted)),
                _ => None,
            }
        }
        shapes.iter().find_map(|c| walk(&c.shape, wanted))
    }

    fn tap_button(hud: &mut MobileHud, world: &World, screen: Vec2, label: &str) -> bool {
        let ctx = egui::Context::default();
        let mut at = None;
        for frame in 0..8 {
            let events = match (frame, at) {
                (5, Some(p)) => vec![egui::Event::PointerMoved(p), egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }],
                (6, Some(p)) => vec![egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }],
                _ => vec![],
            };
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), events, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                let view = MobileView { world, tables: None, chat: Vec::new(), client_root: std::path::Path::new("/nonexistent"), anchors: Vec::new() };
                hud.paint(ui.ctx(), &view);
            });
            output.textures_delta.clear();
            if frame == 4 {
                at = text_at(&output.shapes, label);
            }
        }
        at.is_some()
    }

    #[test]
    fn taking_off_worn_gear_from_the_inventory_sends_the_request() {
        let mut world = World::default();
        world.inventory.items = vec![l2_net::game::packets::InventoryItem {
            type1: 0, object_id: 101, item_id: 2369, count: 1, type2: 0, custom_type1: 0, equipped: true, body_part: 0x80, enchant: 0, custom_type2: 0,
        }];
        let mut hud = MobileHud::default();
        hud.panel = Panel::Inventory;
        hud.picked = Some(Picked::Item(101));
        assert!(tap_button(&mut hud, &world, vec2(2400.0, 1080.0), "Tirar"), "no Tirar button drawn");
        assert!(
            hud.pending.iter().any(|o| matches!(o, HudOut::Net(NetCommand::UseItem { object_id: 101, .. }))),
            "Tirar sent nothing: {:?}",
            hud.pending.iter().map(|o| format!("{o:?}")).collect::<Vec<_>>()
        );
    }

    #[test]
    fn hud_draws_shapes_on_a_phone_sized_screen() {
        let ctx = egui::Context::default();
        ctx.set_zoom_factor(1.0);
        let world = World::default();
        let mut hud = MobileHud::default();
        let mut shapes = 0;
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(873.0, 393.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                let view = MobileView { world: &world, tables: None, chat: Vec::new(), client_root: std::path::Path::new("/nonexistent"), anchors: Vec::new() };
                hud.paint(ui.ctx(), &view);
            });
            output.textures_delta.clear();
            shapes = output.shapes.len();
        }
        assert!(shapes > 5, "only {shapes} shapes");
    }
}

/// Draws the HUD of a made-up scene into a PNG (`HUD_PREVIEW=/tmp/hud.png cargo test hud_preview`),
/// with a small software rasteriser for egui's meshes, to look at the layout without a phone.
#[cfg(test)]
mod preview {
    use super::*;
    use egui::epaint::{ImageData, Primitive};
    use l2_net::game::packets::SkillEntry;
    use std::collections::HashMap;

    fn world() -> World {
        use crate::lobby::{PawnLook, lobby_entity};
        use l2_dat::logongrp::Spot;
        let look = PawnLook { race: 4, sex: 0, class_id: 53, face: 0, hair_style: 0, hair_color: 0, equipped: Default::default(), enchant_effect: 0 };
        let mut me = lobby_entity(1, look, Spot { x: 83288.0, y: 148300.0, z: -3452.0, yaw: 0.0 });
        me.name = "Inacio".into();
        me.level = 81;
        me.hp = Some((2574, 2574));
        me.mp = Some((1200, 1719));
        me.cp = Some((1802, 1802));
        let mut npc = me.clone();
        npc.object_id = 7;
        npc.name = "Clarissa".into();
        npc.level = 70;
        npc.kind = EntityKind::Npc { npc_id: 30080, rhand: 0, chest: 0, lhand: 0, attackable: false };
        if std::env::var("HUD_PREVIEW_PANEL").as_deref() == Ok("tinfo") {
            npc.name = "Pan Dryad".into();
            npc.level = 0;
            npc.kind = EntityKind::Npc { npc_id: 25019, rhand: 0, chest: 0, lhand: 0, attackable: true };
        }
        npc.position.x += 300.0;
        let mut world = World::default();
        world.me = Some(me);
        world.entities.insert(7, npc);
        world.target = Some(7);
        world.target_color = Some(56);
        world.skills = [(3, 5, false), (1177, 3, false), (141, 1, true)].map(|(id, level, passive)| SkillEntry { id, level, passive }).to_vec();
        world.buffs = [1040, 1068, 1035, 1077, 1086, 1204, 1045, 1048, 1062, 1059, 1268, 1242].iter().map(|&skill_id| l2_net::game::packets::Buff { skill_id, level: 1, duration: 3480 }).collect();
        world.buffs_at = Some(std::time::Instant::now());
        world.shortcuts = [(0, 3), (1, 1177), (2, 255), (3, 260), (4, 994), (5, 190), (6, 121), (7, 312)]
            .iter()
            .map(|&(slot, skill_id)| l2_net::game::packets::Shortcut { slot, kind: l2_net::game::packets::ShortcutKind::Skill { skill_id, level: 1 }, character_type: 1 })
            .collect();
        let item = |object_id: i32, item_id: i32, count: i32, type2: i16, equipped: bool, enchant: i16| l2_net::game::packets::InventoryItem {
            type1: 0, object_id, item_id, count, type2, custom_type1: 0, equipped,
            body_part: match item_id { 2369 => 0x80, 1146 => 0x400, 1147 => 0x800, _ => 0 },
            enchant, custom_type2: 0,
        };
        world.inventory.items = vec![
            item(100, 57, 1_234_567, 4, false, 0),
            item(101, 2369, 1, 0, true, 4),
            item(102, 1146, 1, 1, true, 0),
            item(103, 1147, 1, 1, true, 0),
            item(104, 1060, 87, 5, false, 0),
            item(105, 1835, 4210, 5, false, 0),
            item(106, 736, 12, 5, false, 0),
            item(107, 1864, 300, 5, false, 0),
            item(108, 1869, 45, 5, false, 0),
            item(109, 112, 1, 2, false, 0),
            item(110, 6364, 1, 0, false, 16),
            item(111, 81, 1, 0, false, 7),
            item(112, 78, 1, 0, false, 0),
            item(113, 2400, 1, 1, false, 3),
            item(114, 1463, 65_000, 5, false, 0),
        ];
        world.windows.learnable = Some(l2_net::game::packets::AcquireSkillList {
            mode: 0,
            skills: [(1011, 6, 20), (1012, 1, 20), (1015, 2, 25), (1040, 2, 25), (1078, 1, 30)]
                .map(|(id, next_level, requirements)| l2_net::game::packets::LearnableSkill { id, next_level, max_level: next_level, sp_cost: 4300, requirements })
                .to_vec(),
        });
        if std::env::var("HUD_PREVIEW_PANEL").is_ok_and(|p| p == "buy") {
            let priced = |item_id: i32, price: i32| l2_net::game::packets::PricedItem {
                item: l2_net::game::packets::TradeItem { type1: 0, object_id: 0, item_id, count: 1, type2: 0, custom_type1: 0, body_part: 0, enchant: 0, custom_type2: 0 },
                price,
            };
            world.windows.buy = Some(l2_net::game::packets::ShopList { money: 1_234_567, list_id: 9001, items: vec![priced(6364, 0), priced(81, 0), priced(78, 0), priced(2400, 0), priced(1463, 0), priced(1835, 0)] });
        }
        if std::env::var("HUD_PREVIEW_PANEL").is_ok_and(|p| p == "shop") {
            let product = |item_id: i32, count: i32| l2_net::game::packets::MultiSellProduct { item_id, body_part: 0, type2: 0, count, enchant: 0 };
            let cost = |item_id: i32, count: i32| l2_net::game::packets::MultiSellIngredient { item_id, type2: 4, count, enchant: 0 };
            let mut shop = killer_world::multisell::MultiSellState::default();
            shop.receive(&l2_net::game::packets::MultiSellList {
                list_id: 9001, page: 1, finished: true, page_size: 40,
                entries: [(2369, 1, 15000), (1060, 10, 400), (1835, 1000, 9000), (736, 5, 1500), (1146, 1, 32000)]
                    .iter()
                    .enumerate()
                    .map(|(i, &(item, count, price))| l2_net::game::packets::MultiSellEntry { entry_id: i as i32 + 1, stackable: 1, products: vec![product(item, count)], ingredients: vec![cost(57, price)] })
                    .collect(),
            }).unwrap();
            world.windows.multisell = Some(shop);
        }
        world.stats.load = 3120;
        world.stats.max_load = 69000;
        world.skills.extend([(16, 9), (56, 12), (99, 2), (130, 1), (1001, 3), (1011, 5)].map(|(id, level)| SkillEntry { id, level, passive: false }));
        world.npc_html = std::env::var("HUD_PREVIEW_HTML").ok().map(|path| l2_net::game::packets::NpcHtmlMessage { npc_object_id: 7, html: std::fs::read_to_string(path).unwrap(), item_id: 0 });
        world
    }

    fn rasterise(output: &egui::FullOutput, ctx: &egui::Context, textures: &mut HashMap<egui::TextureId, (usize, usize, Vec<Color32>)>, size: [usize; 2], ppp: f32) -> Vec<u8> {
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
            let ImageData::Color(image) = &delta.image;
            let [w, h] = image.size;
            match delta.pos {
                None => {
                    textures.insert(*id, (w, h, image.pixels.clone()));
                }
                Some([x0, y0]) => {
                    if let Some((tw, _, pixels)) = textures.get_mut(id) {
                        for y in 0..h {
                            for x in 0..w {
                                pixels[(y0 + y) * *tw + x0 + x] = image.pixels[y * w + x];
                            }
                        }
                    }
                }
            }
            }
        }
        let mut canvas = vec![[60f32, 70.0, 60.0]; size[0] * size[1]];
        for clipped in ctx.tessellate(output.shapes.clone(), ppp) {
            let Primitive::Mesh(mesh) = clipped.primitive else { continue };
            let Some((tw, th, tex)) = textures.get(&mesh.texture_id) else { continue };
            let clip = clipped.clip_rect;
            for tri in mesh.indices.chunks(3) {
                let v = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize]);
                let p = v.map(|v| (v.pos.x * ppp, v.pos.y * ppp));
                let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
                if area.abs() < 1e-6 {
                    continue;
                }
                let min_x = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).max(clip.min.x * ppp).max(0.0) as usize;
                let max_x = (p.iter().map(|q| q.0).fold(f32::MIN, f32::max).min(clip.max.x * ppp).min(size[0] as f32 - 1.0)).max(0.0) as usize;
                let min_y = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).max(clip.min.y * ppp).max(0.0) as usize;
                let max_y = (p.iter().map(|q| q.1).fold(f32::MIN, f32::max).min(clip.max.y * ppp).min(size[1] as f32 - 1.0)).max(0.0) as usize;
                for y in min_y..=max_y {
                    for x in min_x..=max_x {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[2].0 - px) * (p[1].1 - py)) / area;
                        let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[0].0 - px) * (p[2].1 - py)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                            continue;
                        }
                        let u = v[0].uv.x * w0 + v[1].uv.x * w1 + v[2].uv.x * w2;
                        let t = v[0].uv.y * w0 + v[1].uv.y * w1 + v[2].uv.y * w2;
                        let texel = tex[((t * *th as f32) as usize).min(th - 1) * tw + ((u * *tw as f32) as usize).min(tw - 1)];
                        let c: [f32; 4] = std::array::from_fn(|k| {
                            let a = [v[0].color, v[1].color, v[2].color].map(|c| c.to_array()[k] as f32);
                            (a[0] * w0 + a[1] * w1 + a[2] * w2) / 255.0 * texel.to_array()[k] as f32 / 255.0
                        });
                        let dst = &mut canvas[y * size[0] + x];
                        for k in 0..3 {
                            dst[k] = c[k] * 255.0 + dst[k] * (1.0 - c[3]);
                        }
                    }
                }
            }
        }
        canvas.iter().flat_map(|c| [c[0] as u8, c[1] as u8, c[2] as u8, 255]).collect()
    }

    #[test]
    fn hud_preview() {
        let Ok(out) = std::env::var("HUD_PREVIEW") else { return };
        let ctx = egui::Context::default();
        // HUD_PREVIEW_PHONE=1: the phone as it really runs, 2400 x 1080 pixels at one point each.
        let phone = std::env::var("HUD_PREVIEW_PHONE").is_ok();
        let ppp = if phone { 1.0 } else { 2.0 };
        let screen = if phone { vec2(2400.0, 1080.0) } else { vec2(873.0, 393.0) };
        let world = world();
        let tables = std::env::var("HUD_PREVIEW_CLIENT").ok().map(|root| {
            let mut client = killer_assets::client::Client::open(std::path::Path::new(&root)).unwrap();
            client.tables().unwrap()
        });
        let root = std::env::var("HUD_PREVIEW_CLIENT").unwrap_or_default();
        let line = |kind: i32, sender: &str, text: &str| ChatLine { kind, sender: sender.into(), text: text.into(), group: 0, color: None, system: None, tables: None };
        let chat = vec![
            line(0, "", "Welcome to Lineage II."),
            line(0, "Armageddon", "vendo 1B adena"),
            line(1, "Tyrok", "WTB spiritshots cheap"),
            line(3, "Inacio", "vamos pra Dragon Valley?"),
            line(4, "Clarice", "boa noite clã!"),
        ];
        let mut hud = MobileHud::default();
        match std::env::var("HUD_PREVIEW_PANEL").as_deref() {
            Ok("skills") => {
                hud.panel = Panel::Skills;
                hud.picked = Some(Picked::Skill(1177));
            }
            Ok("inventory") => {
                hud.panel = Panel::Inventory;
                hud.picked = Some(Picked::Item(101));
            }
            Ok("learn") => {
                hud.panel = Panel::Skills;
                hud.skill_tab = 2;
                hud.picked = Some(Picked::Learn(1011));
            }
            Ok("teleport") => {
                hud.panel = Panel::Teleport;
                hud.teleport_pick = Some(25);
            }
            Ok("shop") => {
                hud.shop_pick = Some(1);
                hud.shop_amount = 3;
            }
            Ok("buy") => {
                hud.buy_cart = vec![(6364, 1), (1463, 500)];
                hud.shop_pick = Some(1463);
            }
            Ok("macros") => {
                hud.panel = Panel::Macros;
                hud.macro_icon_picker = true;
                hud.macro_edit = Some(l2_net::game::packets::Macro {
                    id: 5, name: "Caçar".into(), description: String::new(), acronym: "CÇ".into(), icon: 12,
                    commands: vec![
                        l2_net::game::packets::MacroCommand { index: 1, kind: 3, skill_id: 0, shortcut_id: 0, command: "/nexttarget".into() },
                        l2_net::game::packets::MacroCommand { index: 2, kind: 1, skill_id: 1177, shortcut_id: 0, command: String::new() },
                        l2_net::game::packets::MacroCommand { index: 3, kind: 3, skill_id: 0, shortcut_id: 0, command: "/attack".into() },
                    ],
                });
            }
            Ok("actions") => hud.panel = Panel::Actions,
            Ok("status") => hud.panel = Panel::Character,
            Ok("menu") => hud.panel = Panel::Menu,
            Ok("picker") => hud.panel = Panel::Picker,
            Ok("tinfo") => hud.target_info = true,
            Ok("map") => {
                hud.panel = Panel::Map;
                hud.map_range = 40_000.0;
                hud.map_raids = true;
            }
            Ok("slot") => hud.slot_menu = Some((2, pos2(800.0, 300.0))),
            Ok("system") => hud.panel = Panel::System,
            Ok("chat") => {
                hud.chat_open = true;
                hud.chat_focus = true;
            }
            _ => {}
        }
        if std::env::var("HUD_PREVIEW_EDIT").is_ok() {
            hud.layout_path = Some(std::env::temp_dir().join("hud_preview_layout.json"));
            hud.start_editing();
            hud.layout.profile_mut().set(Elem::Slot(3), Place { dx: -60.0, dy: -20.0, scale: 1.3, alpha: 0.8, hidden: false });
            hud.layout.profile_mut().set(Elem::Slot(9), Place { dx: -250.0, dy: 30.0, scale: 1.0, alpha: 1.0, hidden: false });
            hud.layout.profile_mut().set(Elem::Radar, Place { hidden: true, ..Place::default() });
            hud.layout.profile_mut().set(Elem::Chat, Place { dx: 0.0, dy: -40.0, scale: 0.9, alpha: 1.0, hidden: false });
            hud.editor.as_mut().unwrap().selected = Some(Elem::Slot(3));
        }
        let mut textures = HashMap::new();
        let mut image = Vec::new();
        for frame in 0..40 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), ..Default::default() };
            ctx.set_pixels_per_point(ppp);
            let mut output = ctx.run_ui(input, |ui| {
                let view = MobileView { world: &world, tables: tables.as_ref(), chat: chat.iter().collect(), client_root: std::path::Path::new(&root) , anchors: Vec::new() };
                hud.paint(ui.ctx(), &view);
            });
            if frame > 30 {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            image = rasterise(&output, &ctx, &mut textures, [(screen.x * ppp) as usize, (screen.y * ppp) as usize], ppp);
            output.textures_delta.clear();
        }
        killer_assets::textures::write_png(std::path::Path::new(&out), (screen.x * ppp) as u32, (screen.y * ppp) as u32, &image).unwrap();
    }
}
