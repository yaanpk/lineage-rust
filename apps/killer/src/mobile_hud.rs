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

/// What the HUD asks the app to do after the frame.
#[derive(Debug, Clone, PartialEq)]
pub enum HudOut {
    Net(NetCommand),
    /// Acts on an object the way a tap on it in the world would (talk, attack, pick up).
    Act(i32),
    CloseHtml,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Panel {
    #[default]
    None,
    Inventory,
    Skills,
    Character,
    Menu,
}

#[derive(Debug)]
pub struct MobileHud {
    panel: Panel,
    page: i32,
    dialog: crate::npc_html::DialogState,
    icons: Option<crate::hud_icons::HudIcons>,
    radar_range: f32,
    chat_open: bool,
    chat_text: String,
    /// The touch the HUD took on its `Started`, so the rest of that finger goes to egui too.
    captured: Option<u64>,
    pub pending: Vec<HudOut>,
    inv_filter: usize,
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
            captured: None,
            pending: Vec::new(),
            inv_filter: 0,
        }
    }
}

pub struct MobileView<'a> {
    pub world: &'a World,
    pub tables: Option<&'a DatTables>,
    pub chat: Vec<&'a ChatLine>,
    pub client_root: &'a std::path::Path,
}

const PANEL: Color32 = Color32::from_rgba_premultiplied(12, 14, 20, 200);
const EDGE: Color32 = Color32::from_rgba_premultiplied(150, 130, 90, 220);
const GOLD: Color32 = Color32::from_rgb(232, 205, 140);
const CP: Color32 = Color32::from_rgb(214, 150, 40);
const HP: Color32 = Color32::from_rgb(190, 40, 40);
const MP: Color32 = Color32::from_rgb(40, 90, 200);
const EXP: Color32 = Color32::from_rgb(220, 200, 70);

impl MobileHud {
    /// Decides whether a touch belongs to the HUD: one that starts over an egui area is the
    /// HUD's until it lifts.
    pub fn captures(&mut self, ctx: &egui::Context, touch: &winit::event::Touch) -> bool {
        use winit::event::TouchPhase;
        let ppp = f64::from(ctx.pixels_per_point().max(0.01));
        let pos = pos2((touch.location.x / ppp) as f32, (touch.location.y / ppp) as f32);
        match touch.phase {
            TouchPhase::Started => {
                let over = self.covers(ctx, pos);
                if over {
                    self.captured = Some(touch.id);
                }
                over
            }
            TouchPhase::Moved => self.captured == Some(touch.id),
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let mine = self.captured == Some(touch.id);
                if mine {
                    self.captured = None;
                }
                mine
            }
        }
    }

    pub fn wants_keyboard(&self) -> bool {
        self.chat_open
    }

    fn covers(&self, ctx: &egui::Context, pos: Pos2) -> bool {
        ctx.layer_id_at(pos).is_some_and(|layer| layer.order != egui::Order::Background)
    }

    pub fn paint(&mut self, ctx: &egui::Context, view: &MobileView) {
        self.icons.get_or_insert_with(|| crate::hud_icons::HudIcons::new(view.client_root.to_path_buf())).poll(ctx);
        let screen = ctx.content_rect();
        self.status_panel(ctx, view);
        self.target_panel(ctx, view, screen);
        self.radar(ctx, view, screen);
        self.menu_buttons(ctx, screen);
        self.skill_bar(ctx, view, screen);
        self.buffs(ctx, view);
        self.chat_box(ctx, view, screen);
        match self.panel {
            Panel::Inventory => self.inventory_window(ctx, view, screen),
            Panel::Skills => self.skills_window(ctx, view, screen),
            Panel::Character => self.character_window(ctx, view, screen),
            Panel::Menu => self.menu_window(ctx, view, screen),
            Panel::None => {}
        }
        self.html_window(ctx, view, screen);
    }

    fn status_panel(&mut self, ctx: &egui::Context, view: &MobileView) {
        let Some(me) = view.world.me.as_ref() else { return };
        egui::Area::new(egui::Id::new("m_status")).fixed_pos(pos2(6.0, 6.0)).order(egui::Order::Middle).show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(vec2(214.0, 74.0), Sense::click());
            let p = ui.painter();
            p.rect(rect, CornerRadius::same(6), PANEL, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
            p.text(rect.min + vec2(8.0, 4.0), Align2::LEFT_TOP, format!("Lv {}  {}", me.level, me.name), FontId::proportional(13.0), GOLD);
            let bar = |y: f32, value: Option<(i32, i32)>, color: Color32, label: &str| {
                let r = Rect::from_min_size(rect.min + vec2(8.0, y), vec2(rect.width() - 16.0, 11.0));
                draw_bar(p, r, value, color, label);
            };
            bar(22.0, me.cp, CP, "CP");
            bar(35.0, me.hp, HP, "HP");
            bar(48.0, me.mp, MP, "MP");
            let exp = view.world.user_extras.as_ref().map_or(0.0, |extras| extras.exp_percent);
            let r = Rect::from_min_size(rect.min + vec2(8.0, 62.0), vec2(rect.width() - 16.0, 6.0));
            p.rect_filled(r, CornerRadius::same(2), Color32::from_gray(30));
            let fraction = if exp > 1.0 { exp / 100.0 } else { exp };
            p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * fraction.clamp(0.0, 1.0), r.height())), CornerRadius::same(2), EXP);
            p.text(r.right_center() + vec2(-2.0, 0.0), Align2::RIGHT_CENTER, format!("{:.2}%", fraction * 100.0), FontId::proportional(8.0), Color32::WHITE);
            if response.clicked() {
                self.toggle(Panel::Character);
            }
        });
    }

    fn target_panel(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(id) = view.world.target else { return };
        let Some(target) = view.world.entity(id) else { return };
        let width = 214.0;
        let pos = pos2(226.0, 6.0);
        egui::Area::new(egui::Id::new("m_target")).fixed_pos(pos).order(egui::Order::Middle).show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
            let p = ui.painter();
            p.rect(rect, CornerRadius::same(6), PANEL, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
            let name = entity_name(target, view.tables);
            let level = if target.level > 0 { format!("Lv {} ", target.level) } else { String::new() };
            p.text(rect.min + vec2(8.0, 4.0), Align2::LEFT_TOP, format!("{level}{name}"), FontId::proportional(12.0), name_color(target));
            let bar = Rect::from_min_size(rect.min + vec2(8.0, 22.0), vec2(rect.width() - 44.0, 11.0));
            let percent = target.hp.filter(|(_, max)| *max > 0).map(|(cur, max)| cur as f32 / max as f32);
            draw_bar(p, bar, target.hp, HP, "");
            if let Some(f) = percent {
                p.text(bar.center(), Align2::CENTER_CENTER, format!("{:.0}%", f * 100.0), FontId::proportional(9.0), Color32::WHITE);
            }
            let close = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(26.0, 26.0));
            p.rect_filled(close, CornerRadius::same(4), Color32::from_rgb(90, 30, 30));
            p.text(close.center(), Align2::CENTER_CENTER, "X", FontId::proportional(13.0), Color32::WHITE);
            if response.clicked() {
                let at = response.interact_pointer_pos().unwrap_or(rect.center());
                if close.expand(4.0).contains(at) {
                    self.pending.push(HudOut::Net(NetCommand::TargetCancel));
                } else {
                    self.pending.push(HudOut::Act(id));
                }
            }
        });
    }

    fn radar(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(me) = view.world.me.as_ref() else { return };
        let size = 112.0;
        let pos = pos2(screen.right() - size - 6.0, 6.0);
        egui::Area::new(egui::Id::new("m_radar")).fixed_pos(pos).order(egui::Order::Middle).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(size, size + 16.0), Sense::hover());
            let map = Rect::from_min_size(rect.min, vec2(size, size));
            let p = ui.painter();
            let center = map.center();
            let radius = size / 2.0;
            p.circle(center, radius, Color32::from_rgba_premultiplied(10, 20, 18, 190), Stroke::new(1.5, EDGE));
            p.text(center - vec2(0.0, radius - 7.0), Align2::CENTER_CENTER, "N", FontId::proportional(9.0), GOLD);
            for entity in view.world.entities.values() {
                if entity.object_id == me.object_id {
                    continue;
                }
                let d = vec2(entity.position.x - me.position.x, entity.position.y - me.position.y) / self.radar_range * radius;
                if d.length() > radius - 3.0 {
                    continue;
                }
                let color = match &entity.kind {
                    EntityKind::Npc { attackable: true, .. } => Color32::from_rgb(230, 70, 60),
                    EntityKind::Npc { .. } => Color32::from_rgb(90, 220, 110),
                    EntityKind::Player { .. } => Color32::from_rgb(90, 160, 255),
                    EntityKind::Item { .. } => Color32::from_rgb(240, 220, 80),
                };
                let r = if view.world.target == Some(entity.object_id) { 4.0 } else { 2.5 };
                p.circle_filled(center + d, r, color);
            }
            p.circle_filled(center, 3.5, Color32::WHITE);
            let coords = format!("{:.0}, {:.0}, {:.0}", me.position.x, me.position.y, me.position.z);
            p.text(pos2(center.x, map.bottom() + 8.0), Align2::CENTER_CENTER, coords, FontId::proportional(9.0), Color32::from_gray(220));
        });
        let zoom_pos = pos2(screen.right() - size - 6.0 - 30.0, 10.0);
        egui::Area::new(egui::Id::new("m_radar_zoom")).fixed_pos(zoom_pos).order(egui::Order::Middle).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
            if small_button(ui, "+", vec2(26.0, 26.0)) {
                self.radar_range = (self.radar_range / 1.6).max(500.0);
            }
            if small_button(ui, "-", vec2(26.0, 26.0)) {
                self.radar_range = (self.radar_range * 1.6).min(12000.0);
            }
        });
    }

    fn menu_buttons(&mut self, ctx: &egui::Context, screen: Rect) {
        let labels = [("Inventário", Panel::Inventory), ("Habilidades", Panel::Skills), ("Personagem", Panel::Character), ("Menu", Panel::Menu)];
        let width = 58.0;
        let total = labels.len() as f32 * (width + 4.0);
        let right = screen.right() - 112.0 - 6.0 - 36.0;
        let pos = pos2(right - total, 6.0);
        egui::Area::new(egui::Id::new("m_menu")).fixed_pos(pos).order(egui::Order::Middle).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                for (label, panel) in labels {
                    let selected = self.panel == panel;
                    if menu_button(ui, label, vec2(width, 34.0), selected) {
                        self.toggle(panel);
                    }
                }
            });
        });
    }

    /// The shortcut grid: one page of the shortcuts the server keeps (the PC client's bar), 2 rows
    /// of 6 big buttons left of the attack buttons. Tapping uses it; holding removes it.
    fn skill_bar(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let slot = 50.0;
        let gap = 5.0;
        let columns = SKILL_SLOTS / 2;
        let width = columns as f32 * (slot + gap);
        let right = screen.right() - 240.0;
        let pos = pos2((right - width).max(260.0), screen.bottom() - 2.0 * (slot + gap) - 4.0);
        let shortcuts = page_shortcuts(view.world, self.page);
        let fallback: Vec<Shortcut> = if view.world.shortcuts.is_empty() { auto_shortcuts(view.world) } else { Vec::new() };
        egui::Area::new(egui::Id::new("m_skillbar")).fixed_pos(pos).order(egui::Order::Middle).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for row in 0..2 {
                ui.horizontal(|ui| {
                    for column in 0..columns {
                        let index = row * columns + column;
                        let content = shortcuts.get(&(index as i32)).copied().or_else(|| fallback.get(index).copied());
                        let (rect, response) = ui.allocate_exact_size(vec2(slot, slot), Sense::click());
                        let p = ui.painter();
                        let pressed = response.is_pointer_button_down_on();
                        let fill = if pressed { Color32::from_rgb(110, 85, 40) } else { PANEL };
                        p.rect(rect, CornerRadius::same(10), fill, Stroke::new(1.5, EDGE), egui::StrokeKind::Inside);
                        match content {
                            Some(shortcut) => {
                                let (label, color) = shortcut_label(view, shortcut.kind);
                                match self.shortcut_icon(view, shortcut.kind) {
                                    Some(texture) => {
                                        let inner = rect.shrink(3.0);
                                        ui.painter().image(texture, inner, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if pressed { Color32::from_gray(150) } else { Color32::WHITE });
                                        if let ShortcutKind::Item { object_id } = shortcut.kind
                                            && let Some(item) = view.world.inventory.items.iter().find(|i| i.object_id == object_id).filter(|i| i.count > 1)
                                        {
                                            let at = inner.right_bottom() - vec2(2.0, 1.0);
                                            ui.painter().text(at + vec2(1.0, 1.0), Align2::RIGHT_BOTTOM, item.count.to_string(), FontId::proportional(10.0), Color32::BLACK);
                                            ui.painter().text(at, Align2::RIGHT_BOTTOM, item.count.to_string(), FontId::proportional(10.0), Color32::WHITE);
                                        }
                                    }
                                    None => {
                                        ui.painter().text(rect.center(), Align2::CENTER_CENTER, wrap_label(&label, 9, 3), FontId::proportional(9.5), color);
                                    }
                                }
                                if response.clicked() {
                                    if let Some(command) = shortcut_command(shortcut.kind) {
                                        self.pending.push(HudOut::Net(command));
                                    }
                                }
                                if (response.long_touched() || response.secondary_clicked()) && shortcuts.contains_key(&(index as i32)) {
                                    self.pending.push(HudOut::Net(NetCommand::ShortcutDel { slot: self.page * SHORTCUT_SLOTS_PER_PAGE + index as i32 }));
                                }
                            }
                            None => {
                                p.text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(18.0), Color32::from_gray(110));
                                if response.clicked() {
                                    self.panel = Panel::Skills;
                                }
                            }
                        }
                    }
                });
            }
        });
        // Page switch, left of the grid.
        egui::Area::new(egui::Id::new("m_pages")).fixed_pos(pos - vec2(40.0, 0.0)).order(egui::Order::Middle).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
            if arrow_button(ui, true) {
                self.page = (self.page + SHORTCUT_PAGES - 1) % SHORTCUT_PAGES;
            }
            let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, format!("{}", self.page + 1), FontId::proportional(15.0), GOLD);
            if arrow_button(ui, false) {
                self.page = (self.page + 1) % SHORTCUT_PAGES;
            }
        });
    }

    /// Active buffs under the status panel, with the time left.
    fn buffs(&mut self, ctx: &egui::Context, view: &MobileView) {
        if view.world.buffs.is_empty() {
            return;
        }
        let elapsed = view.world.buffs_at.map_or(0, |at| at.elapsed().as_secs() as i32);
        egui::Area::new(egui::Id::new("m_buffs")).fixed_pos(pos2(6.0, 84.0)).order(egui::Order::Middle).show(ctx, |ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            ui.set_max_width(320.0);
            ui.horizontal_wrapped(|ui| {
                for buff in &view.world.buffs {
                    let name = skill_name(view.tables, buff.skill_id, i32::from(buff.level));
                    let left = if buff.duration < 0 { String::new() } else { format_time((buff.duration - elapsed).max(0)) };
                    let icon = self.icon(skill_icon_name(view.tables, buff.skill_id, i32::from(buff.level)));
                    let (rect, _) = ui.allocate_exact_size(vec2(28.0, 38.0), Sense::hover());
                    let p = ui.painter();
                    let square = Rect::from_min_size(rect.min, vec2(28.0, 28.0));
                    match icon {
                        Some(texture) => {
                            p.image(texture, square, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        None => {
                            p.rect_filled(square, CornerRadius::same(3), Color32::from_rgba_premultiplied(20, 30, 50, 200));
                            p.text(square.center(), Align2::CENTER_CENTER, short(&name, 4), FontId::proportional(7.0), Color32::WHITE);
                        }
                    }
                    p.text(rect.center_bottom() + vec2(0.0, 1.0), Align2::CENTER_BOTTOM, left, FontId::proportional(8.0), GOLD);
                }
            });
        });
    }

    fn chat_box(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        // Bottom-left, like the phone clients: the lines, with the Chat button under them.
        let pos = pos2(6.0, screen.bottom() - (12.0 * 5.0 + 8.0) - 32.0);
        egui::Area::new(egui::Id::new("m_chat")).fixed_pos(pos).order(egui::Order::Middle).show(ctx, |ui| {
            let width = 240.0;
            let lines: Vec<String> = view.chat.iter().rev().filter_map(|line| chat_text(line)).take(5).collect();
            let height = 12.0 * 5.0 + 8.0;
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(4), Color32::from_rgba_premultiplied(0, 0, 0, 110));
            for (i, line) in lines.iter().rev().enumerate() {
                p.text(rect.min + vec2(5.0, 4.0 + i as f32 * 12.0), Align2::LEFT_TOP, short(line, 46), FontId::proportional(10.0), Color32::from_gray(235));
            }
            ui.horizontal(|ui| {
                if self.chat_open {
                    let edit = ui.add(egui::TextEdit::singleline(&mut self.chat_text).desired_width(width - 90.0).hint_text("mensagem"));
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if small_button(ui, "Enviar", vec2(48.0, 24.0)) || enter {
                        let text = std::mem::take(&mut self.chat_text);
                        if !text.trim().is_empty() {
                            self.pending.push(HudOut::Net(NetCommand::Say { text, kind: 0, target: String::new() }));
                        }
                    }
                    if small_button(ui, "X", vec2(26.0, 24.0)) {
                        self.chat_open = false;
                    }
                } else if small_button(ui, "Chat", vec2(54.0, 24.0)) {
                    self.chat_open = true;
                }
            });
        });
    }

    fn window<'a>(title: &'a str, screen: Rect, open: &'a mut bool) -> egui::Window<'a> {
        let width = (screen.width() * 0.5).clamp(260.0, 460.0);
        egui::Window::new(title)
            .open(open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(vec2(width, (screen.height() - 120.0).max(160.0)))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 6.0))
            .order(egui::Order::Foreground)
    }

    fn inventory_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let mut open = true;
        Self::window("Inventário", screen, &mut open).show(ctx, |ui| {
            let items = &view.world.inventory.items;
            ui.horizontal(|ui| {
                for (i, label) in ["Tudo", "Equipado", "Consumíveis"].iter().enumerate() {
                    if ui.selectable_label(self.inv_filter == i, *label).clicked() {
                        self.inv_filter = i;
                    }
                }
                ui.label(format!("{} itens", items.len()));
            });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                if items.is_empty() {
                    ui.label("Inventário vazio (o servidor ainda não mandou a lista).");
                }
                for item in items {
                    let keep = match self.inv_filter {
                        1 => item.equipped,
                        2 => item.type2 == 5,
                        _ => true,
                    };
                    if !keep {
                        continue;
                    }
                    let name = item_name(view.tables, item.item_id);
                    let enchant = if item.enchant > 0 { format!("+{} ", item.enchant) } else { String::new() };
                    let count = if item.count > 1 { format!(" ({})", item.count) } else { String::new() };
                    let equipped = if item.equipped { "[E] " } else { "" };
                    let text = egui::RichText::new(format!("{equipped}{enchant}{name}{count}")).size(13.0).color(if item.equipped { GOLD } else { Color32::WHITE });
                    let icon = self.icon(item_icon_name(view.tables, item.item_id));
                    ui.horizontal(|ui| {
                        icon_box(ui, icon, 30.0);
                        if ui.add_sized([ui.available_width() - 40.0, 30.0], egui::Button::new(text)).clicked() {
                            self.pending.push(HudOut::Net(NetCommand::UseItem { object_id: item.object_id, ctrl: false }));
                        }
                        if ui.add_sized([34.0, 30.0], egui::Button::new("★")).clicked() {
                            self.add_shortcut(view, 1, item.object_id, 0);
                        }
                    });
                }
            });
        });
        if !open {
            self.panel = Panel::None;
        }
    }

    fn skills_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let mut open = true;
        Self::window("Habilidades", screen, &mut open).show(ctx, |ui| {
            ui.label("Toque no nome para usar. ★ põe na barra de skills (segure o slot para tirar).");
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                if view.world.skills.is_empty() {
                    ui.label("Nenhuma skill recebida do servidor ainda.");
                }
                for passive in [false, true] {
                    ui.label(egui::RichText::new(if passive { "Passivas" } else { "Ativas" }).color(GOLD).strong());
                    for skill in view.world.skills.iter().filter(|s| s.passive == passive) {
                        let name = skill_name(view.tables, skill.id, skill.level);
                        let icon = self.icon(skill_icon_name(view.tables, skill.id, skill.level));
                        ui.horizontal(|ui| {
                            icon_box(ui, icon, 30.0);
                            let text = egui::RichText::new(format!("{name}  Lv {}", skill.level)).size(13.0);
                            let width = ui.available_width() - if passive { 0.0 } else { 40.0 };
                            let clicked = ui.add_sized([width, 30.0], egui::Button::new(text)).clicked();
                            if !passive {
                                if clicked {
                                    self.pending.push(HudOut::Net(NetCommand::UseSkill { skill_id: skill.id, ctrl: false, shift: false }));
                                }
                                if ui.add_sized([34.0, 30.0], egui::Button::new("★")).clicked() {
                                    self.add_shortcut(view, 2, skill.id, skill.level);
                                }
                            }
                        });
                    }
                }
            });
        });
        if !open {
            self.panel = Panel::None;
        }
    }

    fn character_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let mut open = true;
        Self::window("Personagem", screen, &mut open).show(ctx, |ui| {
            let s = &view.world.stats;
            if let Some(me) = view.world.me.as_ref() {
                ui.label(egui::RichText::new(format!("{}  —  nível {}", me.name, me.level)).color(GOLD).size(15.0));
                let pair = |v: Option<(i32, i32)>| v.map_or("-".to_string(), |(a, b)| format!("{a} / {b}"));
                ui.label(format!("HP {}   MP {}   CP {}", pair(me.hp), pair(me.mp), pair(me.cp)));
            }
            ui.separator();
            egui::Grid::new("m_stats").num_columns(4).spacing(vec2(18.0, 6.0)).show(ui, |ui| {
                let rows = [
                    ("P.Atk", s.p_atk, "M.Atk", s.m_atk),
                    ("P.Def", s.p_def, "M.Def", s.m_def),
                    ("Precisão", s.accuracy, "Evasão", s.evasion),
                    ("Crítico", s.critical, "Vel. Ataque", s.atk_spd),
                    ("Vel. Conjuração", s.cast_spd, "SP", s.sp),
                    ("STR", s.str_, "INT", s.int_),
                    ("DEX", s.dex, "WIT", s.wit),
                    ("CON", s.con, "MEN", s.men),
                    ("Peso", s.load, "Peso máx.", s.max_load),
                ];
                for (a, va, b, vb) in rows {
                    ui.label(a);
                    ui.label(egui::RichText::new(va.to_string()).color(Color32::WHITE));
                    ui.label(b);
                    ui.label(egui::RichText::new(vb.to_string()).color(Color32::WHITE));
                    ui.end_row();
                }
            });
        });
        if !open {
            self.panel = Panel::None;
        }
    }

    fn menu_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let mut open = true;
        Self::window("Menu", screen, &mut open).show(ctx, |ui| {
            let sitting = view.world.me.as_ref().is_some_and(|me| me.sitting);
            let wide = |ui: &mut egui::Ui, label: &str| ui.add_sized([ui.available_width(), 36.0], egui::Button::new(egui::RichText::new(label).size(14.0))).clicked();
            if wide(ui, if sitting { "Levantar" } else { "Sentar" }) {
                self.pending.push(HudOut::Net(NetCommand::ChangeWaitType { standing: sitting }));
            }
            let running = view.world.me.as_ref().is_none_or(|me| me.running);
            if wide(ui, if running { "Andar" } else { "Correr" }) {
                self.pending.push(HudOut::Net(NetCommand::ChangeMoveType { running: !running }));
            }
            if wide(ui, "Pegar item do chão") {
                if let Some(item) = nearest(view.world, |e| matches!(e.kind, EntityKind::Item { .. })) {
                    self.pending.push(HudOut::Act(item));
                }
            }
            if wide(ui, "Alvo mais próximo") {
                if let Some(mob) = nearest(view.world, |e| matches!(e.kind, EntityKind::Npc { attackable: true, .. }) && !e.dead) {
                    self.pending.push(HudOut::Act(mob));
                }
            }
            if wide(ui, "Saudar") {
                self.pending.push(HudOut::Net(NetCommand::SocialAction { action: 2 }));
            }
            ui.separator();
            if wide(ui, "Voltar à seleção de personagem") {
                self.pending.push(HudOut::Net(NetCommand::Restart));
                self.panel = Panel::None;
            }
        });
        if !open {
            self.panel = Panel::None;
        }
    }

    /// The NPC dialog, on the left like the PC client's: a tall dark window with a gold frame.
    fn html_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(html) = view.world.npc_html.as_ref() else { return };
        let title = view.world.entity(html.npc_object_id).map(|e| entity_name(e, view.tables)).filter(|n| !n.is_empty()).unwrap_or_else(|| "NPC".into());
        let sysstring = |id: u32| view.tables.and_then(|t| t.sysstring.get(&id).cloned());
        let nodes = self.dialog.nodes(&html.html, &sysstring).to_vec();
        let width = (screen.width() * 0.36).clamp(260.0, 380.0);
        let max_height = screen.height() - 100.0;
        let frame = egui::Frame::new()
            .fill(Color32::from_rgba_premultiplied(18, 14, 10, 236))
            .stroke(Stroke::new(1.5, Color32::from_rgb(150, 125, 80)))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::same(8));
        let mut close = false;
        let mut clicked = None;
        egui::Area::new(egui::Id::new("m_html"))
            .fixed_pos(pos2(screen.left() + 6.0, screen.top() + 88.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                frame.show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&title).size(14.0).color(GOLD).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let x = egui::Button::new(egui::RichText::new("X").size(13.0).color(Color32::WHITE)).fill(Color32::from_rgb(110, 35, 30)).min_size(vec2(28.0, 24.0));
                            if ui.add(x).clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.add(egui::Separator::default().spacing(4.0));
                    egui::ScrollArea::vertical().max_height(max_height - 40.0).auto_shrink([false, true]).show(ui, |ui| {
                        clicked = crate::npc_html::show(ui, &nodes, &mut self.dialog.fields);
                    });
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

    fn icon(&mut self, name: Option<String>) -> Option<egui::TextureId> {
        self.icons.as_mut()?.get(&name?)
    }

    fn shortcut_icon(&mut self, view: &MobileView, kind: ShortcutKind) -> Option<egui::TextureId> {
        let name = match kind {
            ShortcutKind::Skill { skill_id, level } => skill_icon_name(view.tables, skill_id, level),
            ShortcutKind::Item { object_id } => view.world.inventory.items.iter().find(|i| i.object_id == object_id).and_then(|i| item_icon_name(view.tables, i.item_id)),
            _ => None,
        };
        self.icon(name)
    }

    fn toggle(&mut self, panel: Panel) {
        self.panel = if self.panel == panel { Panel::None } else { panel };
    }

    /// Puts a skill (kind 2) or item (kind 1) on the first free slot of the shown page, through
    /// the server so it is kept like the PC client's shortcuts.
    fn add_shortcut(&mut self, view: &MobileView, kind: i32, id: i32, level: i32) {
        let used = page_shortcuts(view.world, self.page);
        if let Some(free) = (0..SKILL_SLOTS as i32).find(|slot| !used.contains_key(slot)) {
            let character_type = if kind == 2 { level } else { 1 };
            self.pending.push(HudOut::Net(NetCommand::ShortcutReg { kind, slot: self.page * SHORTCUT_SLOTS_PER_PAGE + free, id, character_type }));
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

/// Until the server sends shortcuts, the grid offers the active skills.
fn auto_shortcuts(world: &World) -> Vec<Shortcut> {
    world
        .skills
        .iter()
        .filter(|s| !s.passive)
        .take(SKILL_SLOTS)
        .enumerate()
        .map(|(i, s)| Shortcut { slot: i as i32, kind: ShortcutKind::Skill { skill_id: s.id, level: s.level }, character_type: 1 })
        .collect()
}

fn shortcut_command(kind: ShortcutKind) -> Option<NetCommand> {
    match kind {
        ShortcutKind::Skill { skill_id, .. } => Some(NetCommand::UseSkill { skill_id, ctrl: false, shift: false }),
        ShortcutKind::Item { object_id } => Some(NetCommand::UseItem { object_id, ctrl: false }),
        ShortcutKind::Action { id } => Some(NetCommand::UseAction { id, ctrl: false, shift: false }),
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
        ShortcutKind::Macro { id } => (format!("Macro {id}"), Color32::from_gray(200)),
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

fn draw_bar(p: &egui::Painter, r: Rect, value: Option<(i32, i32)>, color: Color32, label: &str) {
    p.rect_filled(r, CornerRadius::same(2), Color32::from_gray(28));
    let fraction = value.filter(|(_, max)| *max > 0).map_or(0.0, |(cur, max)| (cur as f32 / max as f32).clamp(0.0, 1.0));
    p.rect_filled(Rect::from_min_size(r.min, vec2(r.width() * fraction, r.height())), CornerRadius::same(2), color);
    if !label.is_empty() {
        let text = value.map_or(label.to_string(), |(cur, max)| format!("{label} {cur}/{max}"));
        p.text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(8.5), Color32::WHITE);
    }
}

/// A button with a drawn triangle (the font has no arrow glyphs).
fn arrow_button(ui: &mut egui::Ui, up: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(34.0, 30.0), Sense::click());
    let p = ui.painter();
    let fill = if response.is_pointer_button_down_on() { Color32::from_rgb(80, 66, 38) } else { PANEL };
    p.rect(rect, CornerRadius::same(6), fill, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
    let c = rect.center();
    let (tip, base) = if up { (c.y - 6.0, c.y + 5.0) } else { (c.y + 6.0, c.y - 5.0) };
    p.add(egui::Shape::convex_polygon(vec![pos2(c.x, tip), pos2(c.x + 8.0, base), pos2(c.x - 8.0, base)], GOLD, Stroke::NONE));
    response.clicked()
}

fn small_button(ui: &mut egui::Ui, label: &str, size: Vec2) -> bool {
    ui.add_sized(size, egui::Button::new(egui::RichText::new(label).size(12.0))).clicked()
}

fn menu_button(ui: &mut egui::Ui, label: &str, size: Vec2, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let fill = if selected || response.is_pointer_button_down_on() { Color32::from_rgb(80, 66, 38) } else { PANEL };
    p.rect(rect, CornerRadius::same(6), fill, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(9.5), GOLD);
    response.clicked()
}

fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let cut: String = text.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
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

fn name_color(entity: &Entity) -> Color32 {
    match entity.kind {
        EntityKind::Npc { attackable: true, .. } => Color32::from_rgb(255, 150, 130),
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

pub fn nearest(world: &World, wanted: impl Fn(&Entity) -> bool) -> Option<i32> {
    let me = world.me.as_ref()?;
    world
        .entities
        .values()
        .filter(|e| e.object_id != me.object_id && wanted(e))
        .min_by(|a, b| a.position.distance_squared(me.position).total_cmp(&b.position.distance_squared(me.position)))
        .map(|e| e.object_id)
}

/// The nearest living attackable NPC that isn't the current target, so repeated taps cycle.
pub fn next_target(world: &World) -> Option<i32> {
    let current = world.target;
    nearest(world, |e| matches!(e.kind, EntityKind::Npc { attackable: true, .. }) && !e.dead && Some(e.object_id) != current)
        .or_else(|| nearest(world, |e| matches!(e.kind, EntityKind::Npc { attackable: true, .. }) && !e.dead))
}

#[cfg(test)]
mod paint_tests {
    use super::*;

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
                let view = MobileView { world: &world, tables: None, chat: Vec::new(), client_root: std::path::Path::new("/nonexistent") };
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
        npc.position.x += 300.0;
        let mut world = World::default();
        world.me = Some(me);
        world.entities.insert(7, npc);
        world.target = Some(7);
        world.skills = [(3, 5, false), (1177, 3, false), (141, 1, true)].map(|(id, level, passive)| SkillEntry { id, level, passive }).to_vec();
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
        let ppp = 2.0;
        let screen = vec2(873.0, 393.0);
        let world = world();
        let tables = std::env::var("HUD_PREVIEW_CLIENT").ok().map(|root| {
            let mut client = killer_assets::client::Client::open(std::path::Path::new(&root)).unwrap();
            client.tables().unwrap()
        });
        let root = std::env::var("HUD_PREVIEW_CLIENT").unwrap_or_default();
        let mut hud = MobileHud::default();
        if std::env::var("HUD_PREVIEW_PANEL").is_ok_and(|p| p == "skills") {
            hud.panel = Panel::Skills;
        }
        let mut textures = HashMap::new();
        let mut image = Vec::new();
        for frame in 0..40 {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), ..Default::default() };
            ctx.set_pixels_per_point(ppp);
            let mut output = ctx.run_ui(input, |ui| {
                let view = MobileView { world: &world, tables: tables.as_ref(), chat: Vec::new(), client_root: std::path::Path::new(&root) };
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
