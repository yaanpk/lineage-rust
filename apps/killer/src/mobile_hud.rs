//! Touch HUD for phones, drawn with egui on top of the world: the player's bars, the target,
//! a radar, menu buttons, a skill bar, chat and the inventory / skills / character / NPC
//! dialog windows. It does not depend on `Interface.xdat`, so it works with clients whose
//! interface the desktop HUD can't read yet (Classic).

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Vec2, pos2, vec2};
use killer_assets::client::DatTables;
use killer_world::chat::ChatLine;
use killer_world::net::NetCommand;
use killer_world::world::{Entity, EntityKind, World};

pub const SKILL_SLOTS: usize = 8;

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
    pub skill_bar: [Option<(i32, i32)>; SKILL_SLOTS],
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
            skill_bar: [None; SKILL_SLOTS],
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
        let screen = ctx.content_rect();
        self.status_panel(ctx, view);
        self.target_panel(ctx, view, screen);
        self.radar(ctx, view, screen);
        self.menu_buttons(ctx, screen);
        self.skill_bar(ctx, view, screen);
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
        egui::Area::new(egui::Id::new("m_status")).fixed_pos(pos2(6.0, 6.0)).order(egui::Order::Foreground).show(ctx, |ui| {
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
        let width = 230.0;
        let pos = pos2(screen.center().x - width / 2.0, 6.0);
        egui::Area::new(egui::Id::new("m_target")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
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
        egui::Area::new(egui::Id::new("m_radar")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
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
        egui::Area::new(egui::Id::new("m_radar_zoom")).fixed_pos(zoom_pos).order(egui::Order::Foreground).show(ctx, |ui| {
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
        let width = 64.0;
        let total = labels.len() as f32 * (width + 4.0);
        let right = screen.right() - 112.0 - 6.0 - 36.0;
        let pos = pos2(right - total, 6.0);
        egui::Area::new(egui::Id::new("m_menu")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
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

    fn skill_bar(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let slot = 42.0;
        let total = SKILL_SLOTS as f32 * (slot + 4.0);
        let pos = pos2(screen.center().x - total / 2.0, screen.bottom() - slot - 8.0);
        egui::Area::new(egui::Id::new("m_skillbar")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                for index in 0..SKILL_SLOTS {
                    let (rect, response) = ui.allocate_exact_size(vec2(slot, slot), Sense::click());
                    let p = ui.painter();
                    let pressed = response.is_pointer_button_down_on();
                    let fill = if pressed { Color32::from_rgb(70, 60, 40) } else { PANEL };
                    p.rect(rect, CornerRadius::same(6), fill, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
                    match self.skill_bar[index] {
                        Some((id, level)) => {
                            let name = skill_name(view.tables, id, level);
                            p.text(rect.center(), Align2::CENTER_CENTER, short(&name, 9), FontId::proportional(8.5), Color32::WHITE);
                            if response.clicked() {
                                self.pending.push(HudOut::Net(NetCommand::UseSkill { skill_id: id, ctrl: false, shift: false }));
                            }
                            if response.long_touched() || response.secondary_clicked() {
                                self.skill_bar[index] = None;
                            }
                        }
                        None => {
                            p.text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(16.0), Color32::from_gray(120));
                            if response.clicked() {
                                self.panel = Panel::Skills;
                            }
                        }
                    }
                }
            });
        });
    }

    fn chat_box(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        // Bottom-left, like the phone clients: the lines, with the Chat button under them.
        let pos = pos2(6.0, screen.bottom() - (12.0 * 5.0 + 8.0) - 32.0);
        egui::Area::new(egui::Id::new("m_chat")).fixed_pos(pos).order(egui::Order::Foreground).show(ctx, |ui| {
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
                    if ui.add_sized([ui.available_width(), 30.0], egui::Button::new(text)).clicked() {
                        self.pending.push(HudOut::Net(NetCommand::UseItem { object_id: item.object_id, ctrl: false }));
                    }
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
                        ui.horizontal(|ui| {
                            let text = egui::RichText::new(format!("{name}  Lv {}", skill.level)).size(13.0);
                            let width = ui.available_width() - if passive { 0.0 } else { 40.0 };
                            let clicked = ui.add_sized([width, 30.0], egui::Button::new(text)).clicked();
                            if !passive {
                                if clicked {
                                    self.pending.push(HudOut::Net(NetCommand::UseSkill { skill_id: skill.id, ctrl: false, shift: false }));
                                }
                                if ui.add_sized([34.0, 30.0], egui::Button::new("★")).clicked() {
                                    self.add_to_bar(skill.id, skill.level);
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

    fn html_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(html) = view.world.npc_html.as_ref() else { return };
        let title = view.world.entity(html.npc_object_id).map(|e| entity_name(e, view.tables)).filter(|n| !n.is_empty()).unwrap_or_else(|| "NPC".into());
        let mut open = true;
        let pieces = parse_html(&html.html);
        egui::Window::new(title)
            .id(egui::Id::new("m_html"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(vec2((screen.width() * 0.5).clamp(260.0, 460.0), (screen.height() - 90.0).max(160.0)))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for piece in &pieces {
                        match piece {
                            Piece::Text(text) => {
                                ui.label(egui::RichText::new(text).size(13.0));
                            }
                            Piece::Link { label, action } => {
                                if ui.add_sized([ui.available_width(), 32.0], egui::Button::new(egui::RichText::new(label).size(13.0).color(GOLD))).clicked() {
                                    if let Some(command) = html_action(action) {
                                        self.pending.push(HudOut::Net(command));
                                    }
                                }
                            }
                        }
                    }
                });
            });
        if !open {
            self.pending.push(HudOut::CloseHtml);
        }
    }

    fn toggle(&mut self, panel: Panel) {
        self.panel = if self.panel == panel { Panel::None } else { panel };
    }

    fn add_to_bar(&mut self, id: i32, level: i32) {
        if let Some(slot) = self.skill_bar.iter_mut().find(|s| s.is_some_and(|(sid, _)| sid == id)) {
            *slot = Some((id, level));
        } else if let Some(slot) = self.skill_bar.iter_mut().find(|s| s.is_none()) {
            *slot = Some((id, level));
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

fn small_button(ui: &mut egui::Ui, label: &str, size: Vec2) -> bool {
    ui.add_sized(size, egui::Button::new(egui::RichText::new(label).size(12.0))).clicked()
}

fn menu_button(ui: &mut egui::Ui, label: &str, size: Vec2, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let fill = if selected || response.is_pointer_button_down_on() { Color32::from_rgb(80, 66, 38) } else { PANEL };
    p.rect(rect, CornerRadius::same(6), fill, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.0), GOLD);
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

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    Link { label: String, action: String },
}

/// A small reading of NPC dialog HTML: text, `<a action=...>` links and `<button action=...>`.
pub fn parse_html(html: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut text = String::new();
    let mut rest = html;
    let flush = |text: &mut String, pieces: &mut Vec<Piece>| {
        let cleaned: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if !cleaned.is_empty() {
            pieces.push(Piece::Text(entities(&cleaned.join("\n"))));
        }
        text.clear();
    };
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else { break };
        let tag = &rest[start + 1..start + end];
        let lower = tag.to_ascii_lowercase();
        rest = &rest[start + end + 1..];
        if lower.starts_with("br") || lower.starts_with("p") || lower.starts_with("/p") || lower.starts_with("tr") || lower.starts_with("/tr") {
            text.push('\n');
        } else if lower.starts_with("a ") {
            let action = attribute(tag, "action").unwrap_or_default();
            let close = rest.to_ascii_lowercase().find("</a>").unwrap_or(rest.len());
            let label = strip_tags(&rest[..close]);
            rest = &rest[(close + 4).min(rest.len())..];
            flush(&mut text, &mut pieces);
            pieces.push(Piece::Link { label: entities(label.trim()), action });
        } else if lower.starts_with("button") {
            let action = attribute(tag, "action").unwrap_or_default();
            let label = attribute(tag, "value").unwrap_or_else(|| "OK".into());
            flush(&mut text, &mut pieces);
            pieces.push(Piece::Link { label: entities(&label), action });
        }
    }
    text.push_str(rest);
    flush(&mut text, &mut pieces);
    pieces
}

fn strip_tags(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

fn entities(text: &str) -> String {
    text.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(name) {
        let at = from + found + name.len();
        let after = lower[at..].trim_start();
        if let Some(value) = after.strip_prefix('=') {
            let offset = tag.len() - value.len();
            let value = tag[offset..].trim_start();
            return Some(match value.chars().next() {
                Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or("").to_string(),
                _ => value.split_whitespace().next().unwrap_or("").to_string(),
            });
        }
        from = at;
    }
    None
}

/// `bypass -h X` and `bypass X` go to the server as `X`; `link X` asks for the page `X`.
pub fn html_action(action: &str) -> Option<NetCommand> {
    let action = action.trim();
    if let Some(rest) = action.strip_prefix("bypass") {
        let rest = rest.trim_start();
        let rest = rest.strip_prefix("-h").map(str::trim_start).unwrap_or(rest);
        return (!rest.is_empty()).then(|| NetCommand::Bypass { command: rest.to_string() });
    }
    if let Some(rest) = action.strip_prefix("link") {
        let rest = rest.trim();
        return (!rest.is_empty()).then(|| NetCommand::LinkHtml { link: rest.to_string() });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn npc_html_becomes_text_and_links() {
        let html = "<html><body>Gatekeeper:<br>Where to?<br><a action=\"bypass -h npc_123_Chat 1\">Teleport</a><br><button value=\"Shop\" action=\"bypass -h npc_123_Buy\" width=80></body></html>";
        let pieces = parse_html(html);
        assert_eq!(pieces[0], Piece::Text("Gatekeeper:\nWhere to?".into()));
        assert_eq!(pieces[1], Piece::Link { label: "Teleport".into(), action: "bypass -h npc_123_Chat 1".into() });
        assert_eq!(pieces[2], Piece::Link { label: "Shop".into(), action: "bypass -h npc_123_Buy".into() });
        assert_eq!(html_action("bypass -h npc_123_Chat 1"), Some(NetCommand::Bypass { command: "npc_123_Chat 1".into() }));
        assert_eq!(html_action("link html/x.htm"), Some(NetCommand::LinkHtml { link: "html/x.htm".into() }));
    }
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
                let view = MobileView { world: &world, tables: None, chat: Vec::new() };
                hud.paint(ui.ctx(), &view);
            });
            output.textures_delta.clear();
            shapes = output.shapes.len();
        }
        assert!(shapes > 5, "only {shapes} shapes");
    }
}
