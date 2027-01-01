//! The game's own windows on the phone, laid out like the PC client's: the main menu with its
//! hotkeys, the inventory (Alt+V) as a grid of slots with the PC's tabs, skills (Alt+K),
//! actions (Alt+C), quests (Alt+U), clan (Alt+N), map (Alt+M) and the system menu (Alt+X).
//! Tap a slot to pick it; the bar under the grid uses it or puts it on the shortcut wheel.

use super::*;

const SLOT: f32 = 42.0;
const SLOT_GAP: f32 = 4.0;

/// What the bar under a grid is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Picked {
    Item(i32),
    Skill(i32),
    Action(i32),
    /// A skill of the "Aprender" tab.
    Learn(i32),
}

/// A tab row in the PC client's look: dark tabs, the open one lit and gold.
pub(super) fn game_tabs(ui: &mut egui::Ui, id: &str, selected: &mut usize, labels: &[&str]) -> bool {
    let width = ui.available_width();
    let tab_w = (width / labels.len().max(1) as f32).min(118.0);
    let (row, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    let mut changed = false;
    for (i, label) in labels.iter().enumerate() {
        let rect = Rect::from_min_size(row.min + vec2(i as f32 * tab_w, 0.0), vec2(tab_w - 3.0, 30.0));
        let response = ui.interact(rect, egui::Id::new((id, "tab", i)), Sense::click());
        let on = *selected == i;
        let p = ui.painter();
        let fill = if on { Color32::from_rgb(46, 65, 82) } else if response.is_pointer_button_down_on() { Color32::from_rgb(29, 39, 52) } else { Color32::from_rgb(19, 28, 40) };
        p.rect(rect, CornerRadius { nw: 2, ne: 2, sw: 0, se: 0 }, fill, Stroke::new(1.0, if on { GOLD } else { EDGE }), egui::StrokeKind::Inside);
        if on { p.line_segment([rect.left_top(), rect.right_top()], Stroke::new(2.0, GOLD)); }
        p.text(rect.center(), Align2::CENTER_CENTER, *label, FontId::proportional(12.5), if on { GOLD } else { Color32::from_gray(175) });
        if response.clicked() && !on {
            *selected = i;
            changed = true;
        }
    }
    ui.painter().line_segment([pos2(row.left(), row.bottom()), pos2(row.right(), row.bottom())], Stroke::new(1.0, GOLD));
    ui.add_space(4.0);
    changed
}

/// One slot of a grid: the dark square, the icon and a gold frame when it is the picked one.
fn slot(ui: &mut egui::Ui, icon: Option<egui::TextureId>, fallback: &str, picked: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(SLOT, SLOT), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(10, 10, 12));
    match icon {
        Some(texture) => {
            let tint = if response.is_pointer_button_down_on() { Color32::from_gray(150) } else { Color32::WHITE };
            p.image(texture, rect.shrink(2.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        }
        None => {
            p.text(rect.center(), Align2::CENTER_CENTER, wrap_label(fallback, 6, 3), FontId::proportional(8.0), Color32::from_gray(200));
        }
    }
    let stroke = if picked { Stroke::new(2.5, Color32::from_rgb(255, 200, 60)) } else { Stroke::new(1.0, Color32::from_rgb(70, 62, 48)) };
    p.rect_stroke(rect, CornerRadius::same(3), stroke, egui::StrokeKind::Inside);
    response
}

/// Lays `count` slots out in rows that fill the width; `draw` paints slot `i` and returns its
/// response. Returns the index tapped.
fn grid(ui: &mut egui::Ui, count: usize, mut draw: impl FnMut(&mut egui::Ui, usize) -> egui::Response) -> Option<usize> {
    let columns = (((ui.available_width() + SLOT_GAP) / (SLOT + SLOT_GAP)).floor() as usize).max(1);
    let mut tapped = None;
    ui.spacing_mut().item_spacing = vec2(SLOT_GAP, SLOT_GAP);
    for row in 0..count.div_ceil(columns) {
        ui.horizontal(|ui| {
            for i in row * columns..((row + 1) * columns).min(count) {
                if draw(ui, i).clicked() {
                    tapped = Some(i);
                }
            }
        });
    }
    tapped
}

/// The bar under a grid: what is picked, and what can be done with it.
fn detail_bar(ui: &mut egui::Ui, icon: Option<egui::TextureId>, title: &str, line: &str, buttons: &[&str]) -> Option<usize> {
    let mut pressed = None;
    ui.add(egui::Separator::default().spacing(4.0));
    ui.horizontal(|ui| {
        icon_box(ui, icon, 36.0);
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - buttons.len() as f32 * 78.0).max(80.0));
            ui.label(egui::RichText::new(short(title, 40)).size(13.0).color(GOLD).strong());
            if !line.is_empty() {
                ui.label(egui::RichText::new(short(line, 60)).size(10.5).color(Color32::from_gray(190)));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (i, label) in buttons.iter().enumerate().rev() {
                if text_button(ui, label, vec2(72.0, 34.0), false, if i == 0 { Color32::from_rgb(40, 90, 55) } else { PANEL }) {
                    pressed = Some(i);
                }
            }
        });
    });
    pressed
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Separator::default().spacing(4.0));
    ui.label(egui::RichText::new(text).size(11.0).color(Color32::from_gray(160)));
}

impl MobileHud {
    /// The main menu: the PC client's menu icons, each with its hotkey.
    pub(super) fn main_menu_window(&mut self, ctx: &egui::Context, screen: Rect) {
        // Personagem, Inventário and Habilidades have their own buttons on the HUD.
        const ENTRIES: [(&str, &str, &str, Panel); 5] = [
            ("Ações", "Alt+C", "L2UI_CT1.Icon.Icon_DF_MenuWnd_Action", Panel::Actions),
            ("Missões", "Alt+U", "L2UI_CT1.Icon.Icon_DF_MenuWnd_Quest", Panel::Quests),
            ("Clã", "Alt+N", "L2UI_CT1.Icon.Icon_DF_MenuWnd_Clan", Panel::Clan),
            ("Mapa", "Alt+M", "L2UI_CT1.Icon.Icon_DF_MenuWnd_Map", Panel::Map),
            ("Sistema", "Alt+X", "L2UI_CT1.Icon.Icon_DF_MenuWnd_SystemMenu", Panel::System),
        ];
        let icons: Vec<Option<egui::TextureId>> = ENTRIES.iter().map(|e| self.icon(Some(e.2.to_string()))).collect();
        let mut open = None;
        // One row, so it fits between the minimap and the skill wheel.
        let closed = Self::framed_window(ctx, "m_win_menu", "Menu", screen, |ui| {
            let width = ui.available_width();
            const COLUMNS: usize = 5;
            let (w, h, gap) = ((width - (COLUMNS - 1) as f32 * 6.0) / COLUMNS as f32, 76.0, 6.0);
            let rows = ENTRIES.len().div_ceil(COLUMNS);
            let (area, _) = ui.allocate_exact_size(vec2(width, rows as f32 * (h + gap) - gap), Sense::hover());
            for (i, (label, key, _, panel)) in ENTRIES.iter().enumerate() {
                let rect = Rect::from_min_size(area.min + vec2((i % COLUMNS) as f32 * (w + gap), (i / COLUMNS) as f32 * (h + gap)), vec2(w, h));
                let response = ui.interact(rect, egui::Id::new(("m_main_menu", i)), Sense::click());
                let p = ui.painter();
                let down = response.is_pointer_button_down_on();
                p.rect(rect, CornerRadius::same(6), if down { Color32::from_rgb(70, 56, 32) } else { Color32::from_rgb(24, 21, 17) }, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
                let icon = Rect::from_center_size(pos2(rect.center().x, rect.top() + 25.0), vec2(36.0, 36.0));
                match icons[i] {
                    Some(texture) => {
                        p.image(texture, icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(MENU_ICON_UV, MENU_ICON_UV)), Color32::WHITE);
                    }
                    None => draw_glyph(p, Glyph::Menu, icon.center(), 14.0, GOLD),
                }
                p.text(pos2(rect.center().x, rect.bottom() - 24.0), Align2::CENTER_CENTER, *label, FontId::proportional(12.0), Color32::from_rgb(240, 230, 210));
                p.text(pos2(rect.center().x, rect.bottom() - 10.0), Align2::CENTER_CENTER, *key, FontId::proportional(9.5), Color32::from_gray(140));
                if response.clicked() {
                    open = Some(*panel);
                }
            }
        });
        if let Some(panel) = open {
            self.open_panel(panel);
        } else if closed {
            self.panel = Panel::None;
        }
    }

    pub(super) fn open_panel(&mut self, panel: Panel) {
        self.panel = panel;
        self.picked = None;
        if panel == Panel::Quests {
            self.pending.push(HudOut::Net(NetCommand::RequestQuestList));
        }
    }

    /// Alt+V, laid out like the PC Classic window: what is worn in a strip on top, the bag in
    /// big slots below with the tabs, and adena, weight, slot count and the bin at the bottom.
    pub(super) fn inventory_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        const TABS: [(&str, Option<&str>); 6] = [
            ("Todos", None),
            ("Equip.", Some("L2UI_CT1.InventoryWnd.Inventory_Tab_Equip")),
            ("Consum.", Some("L2UI_CT1.InventoryWnd.Inventory_Tab_Consume")),
            ("Mater.", Some("L2UI_CT1.InventoryWnd.Inventory_Tab_Material")),
            ("Missão", Some("L2UI_CT1.InventoryWnd.Inventory_Tab_Quest")),
            ("Outros", Some("L2UI_CT1.InventoryWnd.Inventory_Tab_ETC")),
        ];
        let all = &view.world.inventory.items;
        let worn = worn_slots(all);
        let worn_ids: std::collections::HashSet<i32> = worn.iter().flatten().map(|i| i.object_id).collect();
        let wanted = |item: &l2_net::game::packets::InventoryItem, tab: usize| match tab {
            1 => (0..=2).contains(&item.type2),
            2 => item.type2 == 5 && is_consumable(view.tables, item.item_id),
            3 => item.type2 == 5 && is_material(view.tables, item.item_id),
            4 => item.type2 == 3,
            5 => item.type2 == 5 && !is_consumable(view.tables, item.item_id) && !is_material(view.tables, item.item_id),
            _ => true,
        };
        let mut items: Vec<l2_net::game::packets::InventoryItem> =
            all.iter().filter(|i| i.item_id != ADENA_ID && !worn_ids.contains(&i.object_id) && wanted(i, self.inv_filter)).cloned().collect();
        if self.inv_sorted {
            let kind = |i: &l2_net::game::packets::InventoryItem| match i.type2 {
                0..=2 => 0,
                5 if is_consumable(view.tables, i.item_id) => 1,
                3 => 3,
                _ => 2,
            };
            items.sort_by_cached_key(|i| (kind(i), -item_grade(view.tables, i.item_id), -i32::from(i.enchant), item_name(view.tables, i.item_id), i.object_id));
        }
        let icons: Vec<Option<egui::TextureId>> = items.iter().map(|i| self.icon(item_icon_name(view.tables, i.item_id))).collect();
        let worn_icons: Vec<Option<egui::TextureId>> = worn.iter().map(|w| w.as_ref().and_then(|i| self.icon(item_icon_name(view.tables, i.item_id)))).collect();
        let tab_icons: Vec<Option<egui::TextureId>> = TABS.iter().map(|t| t.1.and_then(|n| self.icon(Some(n.to_string())))).collect();
        let slot_art = self.icon(Some("L2UI_CT1.InventoryWnd.Inventory_DF_EquipSlot_Classic".to_string()));
        let adena_icon = self.icon(Some("L2UI_CT1.Icon.Icon_DF_Common_Adena".to_string()));
        let weight_icon = self.icon(Some("L2UI_CT1.Icon.Icon_DF_Common_Weight".to_string()));
        let trash_icon = self.icon(Some("L2UI_CT1.Icon.Icon_DF_Common_Trash".to_string()));
        let dye_names: Vec<String> = view.world.henna.info.as_ref().map(|h| h.symbols.iter().filter_map(|s| view.tables.and_then(|t| t.hennagrp.get(&(s.0 as u32))).map(|g| g.icon.clone())).collect()).unwrap_or_default();
        let dye_icons: std::collections::HashMap<String, Option<egui::TextureId>> = dye_names.into_iter().map(|n| { let t = self.icon(Some(n.clone())); (n, t) }).collect();
        let picked = match self.picked {
            Some(Picked::Item(object_id)) => all.iter().find(|i| i.object_id == object_id).cloned(),
            _ => None,
        };
        let picked_icon = picked.as_ref().and_then(|i| self.icon(item_icon_name(view.tables, i.item_id)));
        let adena = all.iter().find(|i| i.item_id == ADENA_ID).map_or(0, |i| i.count);
        let stats = &view.world.stats;
        let limit = view.world.inventory_limit;
        let used = all.len();
        let mut tab = self.inv_filter;
        let mut sorted = self.inv_sorted;
        let mut trash = self.inv_trash;
        let mut tapped: Option<i32> = None;
        let mut action = None;
        let mut destroy: Option<(i32, i32)> = None;
        let big = screen.width() > 900.0;
        let size = Self::status_size(screen);
        let closed = Self::framed_window_sized(ctx, "m_win_inventory", "Inventário", screen, size.x.max(if big { 640.0 } else { 520.0 }), (screen.height() - 30.0).max(size.y), |ui| {
            // Left: what is worn, in the PC doll's places. Right: the bag and its bar.
            let full = ui.available_rect_before_wrap();
            let gap = 4.0;
            let dye_h = 50.0;
            let doll_w = (full.width() * 0.36).min((full.height() - dye_h) * PAPERDOLL_W / PAPERDOLL_H).max(150.0);
            let doll_rect = Rect::from_min_size(full.min, vec2(doll_w, full.height()));
            let scale = (doll_w / PAPERDOLL_W).min((full.height() - dye_h) / PAPERDOLL_H);
            let doll = Rect::from_min_size(doll_rect.min, vec2(PAPERDOLL_W, PAPERDOLL_H) * scale);
            ui.painter().rect(doll_rect, CornerRadius::same(4), Color32::from_rgb(18, 16, 14), Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
            for (k, place) in PAPERDOLL.iter().enumerate() {
                let rect = Rect::from_min_size(doll.min + vec2(place.at.0, place.at.1) * scale, vec2(36.0, 36.0) * scale);
                let response = ui.interact(rect, egui::Id::new(("m_doll", k)), Sense::click());
                let p = ui.painter();
                match (place.art, slot_art, &worn[k]) {
                    (_, _, Some(_)) => {
                        p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(10, 10, 12));
                    }
                    (Some((u, v)), Some(art), None) => {
                        p.image(art, rect, Rect::from_min_size(pos2(u / 256.0, v / 512.0), vec2(36.0 / 256.0, 36.0 / 512.0)), Color32::WHITE);
                    }
                    _ => {
                        p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(28, 26, 22));
                    }
                }
                if let Some(item) = &worn[k] {
                    if let Some(texture) = worn_icons[k] {
                        p.image(texture, rect.shrink(2.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    if item.enchant > 0 {
                        outlined_text(p, rect.left_top() + vec2(2.0, 0.0), Align2::LEFT_TOP, &format!("+{}", item.enchant), 10.0);
                    }
                    grade_badge(p, rect, item_grade(view.tables, item.item_id));
                    let on = picked.as_ref().is_some_and(|i| i.object_id == item.object_id);
                    p.rect_stroke(rect, CornerRadius::same(3), if on { Stroke::new(2.5, Color32::from_rgb(255, 200, 60)) } else { Stroke::new(1.0, Color32::from_rgb(150, 120, 60)) }, egui::StrokeKind::Inside);
                    if response.clicked() {
                        tapped = Some(item.object_id);
                    }
                }
            }
            // The dyes (tattoos) under the doll, as the PC shows them.
            {
                let symbols: Vec<i32> = view.world.henna.info.as_ref().map(|h| h.symbols.iter().map(|s| s.0).collect()).unwrap_or_default();
                let slots = view.world.henna.info.as_ref().map_or(3, |h| h.slots.clamp(symbols.len() as i32, 4).max(3)) as usize;
                let size = 38.0;
                let row_w = slots as f32 * (size + gap) - gap;
                let y = doll_rect.bottom() - dye_h + 4.0;
                let p = ui.painter();
                p.text(pos2(doll_rect.left() + 6.0, y - 2.0), Align2::LEFT_BOTTOM, "Tatuagens", FontId::proportional(10.0), Color32::from_gray(170));
                for i in 0..slots {
                    let rect = Rect::from_min_size(pos2(doll_rect.center().x - row_w / 2.0 + i as f32 * (size + gap), y), vec2(size, size));
                    p.rect(rect, CornerRadius::same(3), Color32::from_rgb(12, 12, 14), Stroke::new(1.0, Color32::from_rgb(90, 80, 60)), egui::StrokeKind::Inside);
                    if let Some(symbol) = symbols.get(i) {
                        let icon = view.tables.and_then(|t| t.hennagrp.get(&(*symbol as u32))).map(|h| h.icon.clone());
                        if let Some(texture) = icon.and_then(|name| dye_icons.get(&name).copied().flatten()) {
                            p.image(texture, rect.shrink(2.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        } else {
                            p.text(rect.center(), Align2::CENTER_CENTER, "•", FontId::proportional(18.0), GOLD);
                        }
                    }
                }
            }
            let right = Rect::from_min_max(pos2(doll_rect.right() + 8.0, full.top()), full.max);
            let mut column = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(egui::Layout::top_down(egui::Align::Min)));
            let ui = &mut column;
            let width = ui.available_width();
            let cell = ((width + gap) / 7.0 - gap).clamp(40.0, 52.0);
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            // Tabs, count and the sort switch.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let tab_width = ((ui.available_width() - 140.0) / TABS.len() as f32).max(28.0);
                for (i, (label, _)) in TABS.iter().enumerate() {
                    let (rect, response) = ui.allocate_exact_size(vec2(tab_width, 30.0), Sense::click());
                    let on = tab == i;
                    let p = ui.painter();
                    p.rect(rect, CornerRadius { nw: 5, ne: 5, sw: 0, se: 0 }, if on { Color32::from_rgb(82, 64, 34) } else { Color32::from_rgb(28, 24, 19) }, Stroke::new(1.0, if on { GOLD } else { EDGE }), egui::StrokeKind::Inside);
                    match tab_icons[i] {
                        Some(texture) => {
                            p.image(texture, Rect::from_center_size(rect.center(), vec2(32.0, 16.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if on { Color32::WHITE } else { Color32::from_gray(170) });
                        }
                        None => {
                            p.text(rect.center(), Align2::CENTER_CENTER, *label, FontId::proportional(12.0), if on { GOLD } else { Color32::from_gray(175) });
                        }
                    }
                    if response.clicked() {
                        tab = i;
                    }
                }
                ui.label(egui::RichText::new(if limit > 0 { format!("{used}/{limit}") } else { used.to_string() }).size(12.0).color(Color32::from_gray(200)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if text_button(ui, "Organizar", vec2(80.0, 28.0), sorted, PANEL) {
                        sorted = !sorted;
                    }
                });
            });
            // The bag.
            let bottom = 40.0 + if picked.is_some() || trash.is_some() { 52.0 } else { 0.0 };
            let bag_h = (ui.available_height() - bottom).max(cell + 8.0);
            egui::ScrollArea::vertical().id_salt("inv_grid").max_height(bag_h).auto_shrink([false, false]).show(ui, |ui| {
                let columns = (((ui.available_width() + gap) / (cell + gap)).floor() as usize).max(1);
                let rows_fill = ((bag_h + gap) / (cell + gap)).floor() as usize;
                let cells = items.len().max(columns * rows_fill).div_ceil(columns) * columns;
                ui.spacing_mut().item_spacing = vec2(gap, gap);
                for row in 0..cells / columns {
                    ui.horizontal(|ui| {
                        for i in row * columns..(row + 1) * columns {
                            let (rect, response) = ui.allocate_exact_size(vec2(cell, cell), Sense::click());
                            let p = ui.painter();
                            let Some(item) = items.get(i) else {
                                p.rect(rect, CornerRadius::same(3), Color32::from_rgb(14, 13, 12), Stroke::new(1.0, Color32::from_rgb(44, 40, 34)), egui::StrokeKind::Inside);
                                continue;
                            };
                            p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(10, 10, 12));
                            match icons[i] {
                                Some(texture) => {
                                    let tint = if response.is_pointer_button_down_on() { Color32::from_gray(150) } else { Color32::WHITE };
                                    p.image(texture, rect.shrink(2.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
                                }
                                None => {
                                    p.text(rect.center(), Align2::CENTER_CENTER, wrap_label(&item_name(view.tables, item.item_id), 7, 3), FontId::proportional(9.0), Color32::from_gray(200));
                                }
                            }
                            if item.count > 1 {
                                outlined_text(p, rect.right_bottom() - vec2(3.0, 1.0), Align2::RIGHT_BOTTOM, &compact_count(item.count), 11.0);
                            }
                            if item.enchant > 0 {
                                outlined_text(p, rect.left_top() + vec2(3.0, 1.0), Align2::LEFT_TOP, &format!("+{}", item.enchant), 11.0);
                            }
                            grade_badge(p, rect, item_grade(view.tables, item.item_id));
                            let on = picked.as_ref().is_some_and(|p| p.object_id == item.object_id);
                            p.rect_stroke(rect, CornerRadius::same(3), if on { Stroke::new(2.5, Color32::from_rgb(255, 200, 60)) } else { Stroke::new(1.0, Color32::from_rgb(70, 62, 48)) }, egui::StrokeKind::Inside);
                            if response.clicked() {
                                tapped = Some(item.object_id);
                            }
                        }
                    });
                }
            });
            // The picked item, or the bin's question.
            if let (Some((object_id, mut amount)), Some(item)) = (trash, all.iter().find(|i| Some(i.object_id) == trash.map(|t| t.0))) {
                ui.add(egui::Separator::default().spacing(4.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    ui.label(egui::RichText::new(short(&format!("Destruir {}?", item_name(view.tables, item.item_id)), 34)).size(13.0).color(Color32::from_rgb(255, 140, 120)).strong());
                    if item.count > 1 {
                        for (label, delta) in [("−", -1), ("+", 1)] {
                            if text_button(ui, label, vec2(32.0, 32.0), false, PANEL) {
                                amount = (amount + delta).clamp(1, item.count);
                            }
                        }
                        if text_button(ui, "Tudo", vec2(46.0, 32.0), false, PANEL) {
                            amount = item.count;
                        }
                        ui.label(egui::RichText::new(group_digits(amount)).size(13.0).color(Color32::WHITE));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if text_button(ui, "Cancelar", vec2(80.0, 34.0), false, PANEL) {
                            trash = None;
                        }
                        if text_button(ui, "Destruir", vec2(80.0, 34.0), false, Color32::from_rgb(130, 35, 28)) {
                            destroy = Some((object_id, amount));
                            trash = None;
                        }
                    });
                });
                if let Some(t) = trash.as_mut() {
                    t.1 = amount;
                }
            } else if let Some(item) = &picked {
                let name = format!("{}{}", if item.enchant > 0 { format!("+{} ", item.enchant) } else { String::new() }, item_name(view.tables, item.item_id));
                let line = if item.count > 1 { format!("Quantidade: {}", group_digits(item.count)) } else if item.equipped { "Equipado".to_string() } else { String::new() };
                let use_label = if (0..=2).contains(&item.type2) { if item.equipped { "Tirar" } else { "Equipar" } } else { "Usar" };
                action = detail_bar(ui, picked_icon, &name, &line, &[use_label, "Atalho"]);
            }
            // Adena, weight and the bin.
            ui.add(egui::Separator::default().spacing(4.0));
            ui.horizontal(|ui| {
                ui.set_height(32.0);
                    // The bin: destroys the picked item, after asking.
                    let (rect, response) = ui.allocate_exact_size(vec2(40.0, 32.0), Sense::click());
                    let p = ui.painter();
                    let armed = picked.is_some();
                    p.rect(rect, CornerRadius::same(4), if response.is_pointer_button_down_on() { Color32::from_rgb(90, 30, 24) } else { Color32::from_rgb(30, 24, 20) }, Stroke::new(1.0, if armed { Color32::from_rgb(220, 90, 70) } else { EDGE }), egui::StrokeKind::Inside);
                    match trash_icon {
                        Some(texture) => {
                            p.image(texture, rect.shrink(4.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if armed { Color32::WHITE } else { Color32::from_gray(120) });
                        }
                        None => draw_bin(p, rect.center(), if armed { Color32::from_rgb(240, 200, 190) } else { Color32::from_gray(120) }),
                    }
                    if response.clicked()
                        && let Some(item) = &picked
                        && !item.equipped
                    {
                        trash = Some((item.object_id, 1));
                    }
                ui.label(egui::RichText::new("Lixeira").size(11.0).color(Color32::from_gray(170)));
                ui.add_space(10.0);
                if let Some(texture) = adena_icon {
                    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    ui.painter().image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                let (rect, _) = ui.allocate_exact_size(vec2(140.0, 24.0), Sense::hover());
                ui.painter().rect(rect, CornerRadius::same(2), Color32::from_rgb(8, 8, 8), Stroke::new(1.0, Color32::from_rgb(70, 62, 48)), egui::StrokeKind::Inside);
                ui.painter().text(rect.right_center() - vec2(6.0, 0.0), Align2::RIGHT_CENTER, group_digits(adena), FontId::proportional(13.0), Color32::WHITE);
                ui.add_space(8.0);
                if let Some(texture) = weight_icon {
                    let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                    ui.painter().image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                let weight = if stats.max_load > 0 { (stats.load as f32 / stats.max_load as f32).clamp(0.0, 1.0) } else { 0.0 };
                let (rect, _) = ui.allocate_exact_size(vec2((ui.available_width() - 4.0).clamp(60.0, 240.0), 18.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(rect, CornerRadius::same(2), Color32::from_rgb(20, 20, 20));
                let color = if weight >= 0.8 { Color32::from_rgb(200, 60, 40) } else if weight >= 0.5 { Color32::from_rgb(210, 160, 40) } else { Color32::from_rgb(200, 170, 60) };
                p.rect_filled(Rect::from_min_size(rect.min, vec2(rect.width() * weight, rect.height())), CornerRadius::same(2), color);
                p.text(rect.center(), Align2::CENTER_CENTER, format!("{:.2}%", weight * 100.0), FontId::proportional(11.0), Color32::WHITE);
            });
        });
        self.inv_sorted = sorted;
        self.inv_trash = trash;
        if tab != self.inv_filter {
            self.inv_filter = tab;
        }
        if let Some(object_id) = tapped {
            self.picked = Some(Picked::Item(object_id));
            self.inv_trash = None;
        }
        if let Some((object_id, count)) = destroy {
            self.pending.push(HudOut::Net(NetCommand::DestroyItem { object_id, count }));
            self.picked = None;
        }
        if let (Some(item), Some(button)) = (picked, action) {
            match button {
                0 => self.pending.push(HudOut::Net(NetCommand::UseItem { object_id: item.object_id, ctrl: false })),
                _ => self.add_shortcut(view, 1, item.object_id, 0),
            }
        }
        if closed {
            self.panel = Panel::None;
            self.inv_trash = None;
        }
    }

    /// Alt+K: active and passive skills as slots, and the skills the class can learn now
    /// (the list the server pushes); the bar uses one, puts it on the wheel or learns it.
    pub(super) fn skills_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let mut tab = self.skill_tab.min(2);
        let learnable: Vec<l2_net::game::packets::LearnableSkill> = view.world.windows.learnable.as_ref().map(|l| l.skills.clone()).unwrap_or_default();
        // One slot per skill: (id, level, passive, learn).
        let shown: Vec<(i32, i32, bool, Option<l2_net::game::packets::LearnableSkill>)> = if tab == 2 {
            learnable.iter().map(|l| (l.id, l.next_level, false, Some(*l))).collect()
        } else {
            view.world.skills.iter().filter(|s| s.passive == (tab == 1)).map(|s| (s.id, s.level, s.passive, None)).collect()
        };
        let icons: Vec<Option<egui::TextureId>> = shown.iter().map(|s| self.icon(skill_icon_name(view.tables, s.0, s.1))).collect();
        let picked = match self.picked {
            Some(Picked::Skill(id)) => view.world.skills.iter().find(|s| s.id == id).map(|s| (s.id, s.level, s.passive, None)),
            Some(Picked::Learn(id)) => learnable.iter().find(|l| l.id == id).map(|l| (l.id, l.next_level, false, Some(*l))),
            _ => None,
        };
        let picked_icon = picked.and_then(|s| self.icon(skill_icon_name(view.tables, s.0, s.1)));
        let (active, passive) = (view.world.skills.iter().filter(|s| !s.passive).count(), view.world.skills.iter().filter(|s| s.passive).count());
        let my_level = view.world.me.as_ref().map_or(0, |me| me.level);
        let sp = view.world.stats.sp;
        let mut tapped = None;
        let mut action = None;
        let closed = Self::framed_window(ctx, "m_win_skills", "Habilidades", screen, |ui| {
            let labels = [format!("Ativas ({active})"), format!("Passivas ({passive})"), format!("Aprender ({})", learnable.len())];
            game_tabs(ui, "skills", &mut tab, &[labels[0].as_str(), labels[1].as_str(), labels[2].as_str()]);
            let grid_h = ui.available_height() - if picked.is_some() { 64.0 } else { 34.0 };
            egui::ScrollArea::vertical().id_salt("skill_grid").max_height(grid_h.max(60.0)).auto_shrink([false, false]).show(ui, |ui| {
                if shown.is_empty() {
                    let empty = match tab {
                        2 => "Nenhuma skill para aprender agora. Suba de nível para liberar mais.",
                        _ if view.world.skills.is_empty() => "O servidor ainda não mandou a lista de skills.",
                        _ => "Nada nesta aba.",
                    };
                    ui.label(egui::RichText::new(empty).color(Color32::from_gray(160)));
                }
                tapped = grid(ui, shown.len(), |ui, i| {
                    let (id, level, _, learn) = shown[i];
                    let response = slot(ui, icons[i], &skill_name(view.tables, id, level), picked.is_some_and(|p| p.0 == id));
                    let p = ui.painter();
                    outlined_text(p, response.rect.right_bottom() - vec2(3.0, 1.0), Align2::RIGHT_BOTTOM, &level.to_string(), 9.0);
                    if learn.is_some_and(|l| l.requirements > my_level) {
                        p.rect_filled(response.rect.shrink(2.0), CornerRadius::same(2), Color32::from_black_alpha(150));
                    }
                    response
                });
            });
            match picked {
                Some((id, level, passive, learn)) => {
                    let name = skill_name(view.tables, id, level);
                    match learn {
                        Some(l) => {
                            let line = format!("Nível {level} · personagem nv {} · {} SP (você tem {sp})", l.requirements, l.sp_cost);
                            action = detail_bar(ui, picked_icon, &name, &line, &["Aprender"]);
                        }
                        None => {
                            let line = format!("Nível {level}{}", if passive { " · passiva" } else { "" });
                            let buttons: &[&str] = if passive { &[] } else { &["Usar", "Atalho"] };
                            action = detail_bar(ui, picked_icon, &name, &line, buttons);
                        }
                    }
                }
                None => hint(ui, if tab == 2 { "Toque numa skill para ver o que ela pede e aprender." } else { "Toque numa skill para ver, usar ou pôr nos atalhos." }),
            }
        });
        if tab != self.skill_tab {
            self.skill_tab = tab;
            self.picked = None;
        }
        if let Some(i) = tapped {
            self.picked = Some(if shown[i].3.is_some() { Picked::Learn(shown[i].0) } else { Picked::Skill(shown[i].0) });
        }
        if let (Some((id, level, _, learn)), Some(button)) = (picked, action) {
            match (learn, button) {
                (Some(_), _) => self.pending.push(HudOut::Net(NetCommand::AcquireSkill { skill_id: id, level, mode: 0 })),
                (None, 0) => self.pending.push(HudOut::Net(NetCommand::UseSkill { skill_id: id, ctrl: self.ctrl, shift: self.shift })),
                (None, _) => self.add_shortcut(view, 2, id, level),
            }
        }
        if closed {
            self.panel = Panel::None;
        }
    }

    /// Alt+C: the actions of `ActionName` by category, with their own icons.
    pub(super) fn actions_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        const TABS: [(&str, &[u32]); 4] = [("Básicas", &[1]), ("Grupo", &[2]), ("Sociais", &[3, 4]), ("Invocação", &[5])];
        let mut tab = self.action_tab.min(TABS.len() - 1);
        let actions: Vec<&l2_dat::Action> = view.tables.map(|t| t.actions.iter().filter(|a| TABS[tab].1.contains(&a.category) && !a.name.is_empty()).collect()).unwrap_or_default();
        let icons: Vec<Option<egui::TextureId>> = actions.iter().map(|a| self.icon((!a.icon.is_empty()).then(|| a.icon.clone()))).collect();
        let picked = match self.picked {
            Some(Picked::Action(id)) => view.tables.and_then(|t| t.actions.iter().find(|a| a.id as i32 == id)),
            _ => None,
        };
        let picked_icon = picked.and_then(|a| self.icon((!a.icon.is_empty()).then(|| a.icon.clone())));
        let mut tapped = None;
        let mut action = None;
        let closed = Self::framed_window(ctx, "m_win_actions", "Ações", screen, |ui| {
            let labels: Vec<&str> = TABS.iter().map(|t| t.0).collect();
            game_tabs(ui, "actions", &mut tab, &labels);
            let grid_h = ui.available_height() - if picked.is_some() { 64.0 } else { 34.0 };
            egui::ScrollArea::vertical().id_salt("action_grid").max_height(grid_h.max(60.0)).auto_shrink([false, false]).show(ui, |ui| {
                if actions.is_empty() {
                    ui.label(egui::RichText::new("Nenhuma ação nesta aba.").color(Color32::from_gray(160)));
                }
                tapped = grid(ui, actions.len(), |ui, i| slot(ui, icons[i], &actions[i].name, picked.is_some_and(|p| p.id == actions[i].id)));
            });
            match picked {
                Some(a) => action = detail_bar(ui, picked_icon, &a.name, &strip_desc(&a.desc), &["Usar", "Atalho"]),
                None => hint(ui, "Toque numa ação para usar ou pôr nos atalhos."),
            }
        });
        if tab != self.action_tab {
            self.action_tab = tab;
            self.picked = None;
        }
        if let Some(i) = tapped {
            self.picked = Some(Picked::Action(actions[i].id as i32));
        }
        if let (Some(a), Some(button)) = (picked, action) {
            let id = a.id as i32;
            match button {
                0 => self.use_action(view, id),
                _ => self.add_shortcut(view, 3, id, 0),
            }
        }
        if closed {
            self.panel = Panel::None;
        }
    }

    /// A shop of the multisell kind (the GM shop, most NPC shops on Classic): each offer is
    /// what you get for what it takes; pick one, choose how many, trade.
    pub(super) fn multisell_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(shop) = view.world.windows.multisell.as_ref() else {
            self.panel = Panel::None;
            return;
        };
        let offers = &shop.offers;
        let mut icon_names: Vec<i32> = offers.iter().flat_map(|o| o.products.iter().flatten().map(|p| p.item_id).chain(o.ingredients.iter().map(|i| i.item_id))).collect();
        icon_names.sort_unstable();
        icon_names.dedup();
        let icons: std::collections::HashMap<i32, Option<egui::TextureId>> = icon_names.iter().map(|&id| (id, self.icon(item_icon_name(view.tables, id)))).collect();
        let picked = self.shop_pick.and_then(|id| offers.iter().find(|o| o.entry_id == id));
        let owned = |item_id: i32| -> i64 { view.world.inventory.items.iter().filter(|i| i.item_id == item_id).map(|i| i64::from(i.count)).sum() };
        let mut amount = self.shop_amount.max(1);
        let mut tapped = None;
        let mut buy = false;
        let closed = Self::framed_window(ctx, "m_win_shop", "Loja", screen, |ui| {
            let list_h = ui.available_height() - if picked.is_some() { 116.0 } else { 26.0 };
            egui::ScrollArea::vertical().id_salt("shop_list").max_height(list_h.max(80.0)).auto_shrink([false, false]).show(ui, |ui| {
                if offers.is_empty() {
                    ui.label(egui::RichText::new("Carregando a lista…").color(Color32::from_gray(160)));
                }
                for offer in offers {
                    let Some(product) = offer.products.iter().flatten().next() else { continue };
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                    let on = picked.is_some_and(|p| p.entry_id == offer.entry_id);
                    let p = ui.painter().with_clip_rect(rect);
                    p.rect(rect, CornerRadius::same(4), if on { Color32::from_rgb(64, 50, 28) } else if response.is_pointer_button_down_on() { Color32::from_rgb(40, 34, 26) } else { Color32::from_rgb(22, 20, 17) }, Stroke::new(1.0, if on { GOLD } else { Color32::from_rgb(50, 44, 36) }), egui::StrokeKind::Inside);
                    let icon = Rect::from_min_size(rect.min + vec2(5.0, 5.0), vec2(36.0, 36.0));
                    p.rect_filled(icon, CornerRadius::same(2), Color32::from_rgb(10, 10, 12));
                    if let Some(Some(texture)) = icons.get(&product.item_id) {
                        p.image(*texture, icon.shrink(1.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    let enchant = if product.enchant > 0 { format!("+{} ", product.enchant) } else { String::new() };
                    let count = if product.count > 1 { format!("  ×{}", group_digits(product.count)) } else { String::new() };
                    p.text(pos2(icon.right() + 8.0, rect.top() + 8.0), Align2::LEFT_TOP, short(&format!("{enchant}{}{count}", item_name(view.tables, product.item_id)), 44), FontId::proportional(13.0), Color32::from_rgb(240, 230, 210));
                    // What it takes, small, under the name.
                    let mut x = icon.right() + 8.0;
                    for ingredient in offer.ingredients.iter().take(4) {
                        let small = Rect::from_min_size(pos2(x, rect.bottom() - 19.0), vec2(15.0, 15.0));
                        if let Some(Some(texture)) = icons.get(&ingredient.item_id) {
                            p.image(*texture, small, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        let have = owned(ingredient.item_id) >= i64::from(ingredient.count);
                        let text = format!("{} {}", group_digits(ingredient.count), short(&item_name(view.tables, ingredient.item_id), 18));
                        let galley = p.layout_no_wrap(text, FontId::proportional(10.0), if have { Color32::from_gray(190) } else { Color32::from_rgb(220, 90, 80) });
                        let w = galley.size().x;
                        p.galley(pos2(small.right() + 3.0, small.top() + 1.0), galley, Color32::WHITE);
                        x = small.right() + 3.0 + w + 10.0;
                    }
                    if response.clicked() {
                        tapped = Some(offer.entry_id);
                    }
                }
            });
            if let Some(offer) = picked {
                let product = offer.products.iter().flatten().next();
                ui.add(egui::Separator::default().spacing(4.0));
                let name = product.map(|p| item_name(view.tables, p.item_id)).unwrap_or_default();
                let cost: Vec<String> = offer.ingredients.iter().map(|i| format!("{} {}", group_digits((i64::from(i.count) * i64::from(amount)).min(i64::from(i32::MAX)) as i32), item_name(view.tables, i.item_id))).collect();
                ui.label(egui::RichText::new(short(&name, 50)).size(13.0).color(GOLD).strong());
                ui.label(egui::RichText::new(short(&format!("Custa: {}", cost.join(", ")), 90)).size(10.5).color(Color32::from_gray(190)));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if offer.stackable != 0 {
                        for (label, delta) in [("−10", -10), ("−", -1)] {
                            if text_button(ui, label, vec2(33.0, 32.0), false, PANEL) {
                                amount = (amount + delta).max(1);
                            }
                        }
                        if amount_box(ui, amount, vec2(64.0, 32.0)) {
                            self.keypad = Some((0, offer.entry_id, String::new()));
                        }
                        for (label, delta) in [("+", 1), ("+10", 10)] {
                            if text_button(ui, label, vec2(33.0, 32.0), false, PANEL) {
                                amount = (amount + delta).min(99_999);
                            }
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if text_button(ui, "Trocar", vec2(72.0, 34.0), false, Color32::from_rgb(40, 90, 55)) {
                            buy = true;
                        }
                    });
                });
            } else {
                hint(ui, "Toque num item para ver o preço e trocar.");
            }
        });
        if let Some(id) = tapped {
            if self.shop_pick != Some(id) {
                amount = 1;
            }
            self.shop_pick = Some(id);
        }
        self.shop_amount = amount;
        if buy && let Some(offer) = picked {
            let amount = if offer.stackable != 0 { amount } else { 1 };
            let name = offer.products.iter().flatten().next().map(|p| item_name(view.tables, p.item_id)).unwrap_or_default();
            let cost: Vec<String> = offer.ingredients.iter().map(|i| format!("{} {}", group_digits((i64::from(i.count) * i64::from(amount)).min(i64::from(i32::MAX)) as i32), item_name(view.tables, i.item_id))).collect();
            let text = format!("Comprar {} × {}?\nCusta: {}", group_digits(amount), short(&name, 40), short(&cost.join(", "), 60));
            self.buy_confirm = Some((text, NetCommand::MultiSellChoose { list_id: shop.list_id, entry_id: offer.entry_id, amount }));
        }
        if closed {
            self.panel = Panel::None;
            self.pending.push(HudOut::CloseShop);
        }
    }

    /// The NPC shop's buy side (`ExBuySellList`), the GM shop included, as the PC client has
    /// it: what is on sale on top, a tap puts it in the list to buy below (tap again for more),
    /// the total, and OK buys the list.
    pub(super) fn buy_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let Some(shop) = view.world.windows.buy.as_ref() else {
            self.panel = Panel::None;
            return;
        };
        let adena = i64::from(view.world.inventory.items.iter().find(|i| i.item_id == ADENA_ID).map_or(shop.money, |i| i.count));
        let mut ids: Vec<i32> = shop.items.iter().map(|i| i.item.item_id).collect();
        ids.sort_unstable();
        ids.dedup();
        let icons: std::collections::HashMap<i32, Option<egui::TextureId>> = ids.iter().map(|&id| (id, self.icon(item_icon_name(view.tables, id)))).collect();
        let price_of = |id: i32| shop.items.iter().find(|i| i.item.item_id == id).map_or(0, |i| i64::from(i.price));
        let mut cart = self.buy_cart.clone();
        cart.retain(|(id, _)| shop.items.iter().any(|i| i.item.item_id == *id));
        let total: i64 = cart.iter().map(|&(id, n)| price_of(id) * i64::from(n)).sum();
        let mut picked = self.shop_pick.filter(|id| cart.iter().any(|c| c.0 == *id));
        let mut ok = false;
        let mut clear = false;
        let closed = Self::framed_window(ctx, "m_win_shop", "Loja", screen, |ui| {
            let gap = 4.0;
            let cell = 46.0;
            let cell_grid = |ui: &mut egui::Ui, entries: &[(i32, i32)], height: f32, highlight: Option<i32>, id: &str| -> Option<i32> {
                let mut hit = None;
                egui::ScrollArea::vertical().id_salt(id).max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                    let columns = (((ui.available_width() + gap) / (cell + gap)).floor() as usize).max(1);
                    let rows = ((height + gap) / (cell + gap)).floor().max(1.0) as usize;
                    let cells = entries.len().max(columns * rows).div_ceil(columns) * columns;
                    ui.spacing_mut().item_spacing = vec2(gap, gap);
                    for row in 0..cells / columns {
                        ui.horizontal(|ui| {
                            for i in row * columns..(row + 1) * columns {
                                let (rect, response) = ui.allocate_exact_size(vec2(cell, cell), Sense::click());
                                let p = ui.painter();
                                let Some(&(item_id, count)) = entries.get(i) else {
                                    p.rect(rect, CornerRadius::same(3), Color32::from_rgb(14, 13, 12), Stroke::new(1.0, Color32::from_rgb(44, 40, 34)), egui::StrokeKind::Inside);
                                    continue;
                                };
                                p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(10, 10, 12));
                                if let Some(Some(texture)) = icons.get(&item_id) {
                                    let tint = if response.is_pointer_button_down_on() { Color32::from_gray(150) } else { Color32::WHITE };
                                    p.image(*texture, rect.shrink(2.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
                                }
                                grade_badge(p, rect, item_grade(view.tables, item_id));
                                if count > 0 {
                                    outlined_text(p, rect.right_bottom() - vec2(3.0, 1.0), Align2::RIGHT_BOTTOM, &compact_count(count), 11.0);
                                }
                                let on = highlight == Some(item_id);
                                p.rect_stroke(rect, CornerRadius::same(3), if on { Stroke::new(2.5, Color32::from_rgb(255, 200, 60)) } else { Stroke::new(1.0, Color32::from_rgb(70, 62, 48)) }, egui::StrokeKind::Inside);
                                if response.clicked() {
                                    hit = Some(item_id);
                                }
                            }
                        });
                    }
                });
                hit
            };
            let room = ui.available_height() - 130.0;
            ui.label(egui::RichText::new("À venda (toque para pôr na lista)").size(12.0).color(Color32::from_gray(200)));
            let on_sale: Vec<(i32, i32)> = shop.items.iter().map(|i| (i.item.item_id, 0)).collect();
            if let Some(id) = cell_grid(ui, &on_sale, (room * 0.55).max(cell), None, "shop_sale") {
                match cart.iter_mut().find(|c| c.0 == id) {
                    Some(c) => c.1 = (c.1 + 1).min(99_999),
                    None => cart.push((id, 1)),
                }
                picked = Some(id);
            }
            ui.add(egui::Separator::default().spacing(4.0));
            ui.label(egui::RichText::new("Para comprar").size(12.0).color(Color32::from_gray(200)));
            if let Some(id) = cell_grid(ui, &cart, (room * 0.45).max(cell), picked, "shop_cart") {
                picked = Some(id);
            }
            // The picked entry of the list: its name, price and how many.
            ui.add(egui::Separator::default().spacing(4.0));
            match picked.and_then(|id| cart.iter().position(|c| c.0 == id)) {
                Some(index) => {
                    let (id, mut count) = cart[index];
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        ui.label(egui::RichText::new(short(&item_name(view.tables, id), 30)).size(12.5).color(GOLD));
                        let price = price_of(id);
                        ui.label(egui::RichText::new(if price == 0 { "grátis".to_string() } else { format!("{} cada", group_digits(price.min(i64::from(i32::MAX)) as i32)) }).size(11.0).color(Color32::from_gray(190)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if text_button(ui, "Tirar", vec2(54.0, 30.0), false, Color32::from_rgb(110, 40, 30)) {
                                count = 0;
                            }
                            for (label, delta) in [("+100", 100), ("+10", 10), ("+", 1)] {
                                if text_button(ui, label, vec2(if delta == 100 { 44.0 } else { 34.0 }, 30.0), false, PANEL) {
                                    count = (count + delta).min(99_999);
                                }
                            }
                            if amount_box(ui, count, vec2(64.0, 30.0)) {
                                self.keypad = Some((1, id, String::new()));
                            }
                            if text_button(ui, "−", vec2(34.0, 30.0), false, PANEL) {
                                count = (count - 1).max(0);
                            }
                        });
                    });
                    if count == 0 {
                        cart.remove(index);
                        picked = None;
                    } else {
                        cart[index].1 = count;
                    }
                }
                None => {
                    ui.label(egui::RichText::new("Toque num item da lista para mudar a quantidade.").size(11.0).color(Color32::from_gray(150)));
                }
            }
            ui.horizontal(|ui| {
                let color = if total > adena { Color32::from_rgb(220, 90, 80) } else { Color32::WHITE };
                ui.label(egui::RichText::new(format!("Preço: {}", if total == 0 && !cart.is_empty() { "grátis".to_string() } else { group_digits(total.min(i64::from(i32::MAX)) as i32) })).size(13.0).color(color));
                ui.label(egui::RichText::new(format!("   Adena: {}", group_digits(adena.min(i64::from(i32::MAX)) as i32))).size(12.0).color(Color32::from_gray(190)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if text_button(ui, "Cancelar", vec2(84.0, 34.0), false, PANEL) {
                        clear = true;
                    }
                    if text_button(ui, "OK", vec2(84.0, 34.0), false, Color32::from_rgb(40, 90, 55)) {
                        ok = true;
                    }
                });
            });
        });
        if clear {
            cart.clear();
            picked = None;
        }
        if ok && !cart.is_empty() {
            let items: usize = cart.len();
            let price = if total == 0 { "grátis".to_string() } else { format!("{} adena", group_digits(total.min(i64::from(i32::MAX)) as i32)) };
            let what = if items == 1 { format!("{} × {}", group_digits(cart[0].1), short(&item_name(view.tables, cart[0].0), 40)) } else { format!("{items} itens") };
            self.buy_confirm = Some((format!("Comprar {what}?\nPreço: {price}"), NetCommand::BuyItems { list_id: shop.list_id, orders: cart.clone() }));
        }
        self.buy_cart = cart;
        self.shop_pick = picked;
        if closed {
            self.panel = Panel::None;
            self.buy_seen = None;
            self.buy_cart.clear();
            self.pending.push(HudOut::CloseShop);
        }
    }

    /// The Classic teleport window (`ExShowTeleportUi`): the places, nearest first or by
    /// name, with their price; pick one and go.
    pub(super) fn teleport_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let here = view.world.me.as_ref().map(|me| (me.position.x, me.position.y));
        let adena = view.world.inventory.items.iter().find(|i| i.item_id == ADENA_ID).map_or(0, |i| i.count);
        let mut places: Vec<(i32, &str, i32, f32)> = crate::teleport_list::TELEPORTS
            .iter()
            .map(|&(id, name, price, x, y)| (id, name, price, here.map_or(0.0, |(hx, hy)| ((x as f32 - hx).powi(2) + (y as f32 - hy).powi(2)).sqrt())))
            .collect();
        let mut tab = self.teleport_tab;
        if tab == 0 {
            places.sort_by(|a, b| a.3.total_cmp(&b.3));
        } else {
            places.sort_by(|a, b| a.1.cmp(b.1));
        }
        let picked = self.teleport_pick.and_then(|id| crate::teleport_list::TELEPORTS.iter().find(|t| t.0 == id).copied());
        let mut tapped = None;
        let mut go = false;
        let closed = Self::framed_window(ctx, "m_win_teleport", "Teleporte", screen, |ui| {
            game_tabs(ui, "teleport", &mut tab, &["Mais perto", "Por nome"]);
            let list_h = ui.available_height() - if picked.is_some() { 60.0 } else { 26.0 };
            egui::ScrollArea::vertical().id_salt("teleport_list").max_height(list_h.max(80.0)).auto_shrink([false, false]).show(ui, |ui| {
                for (id, name, price, distance) in &places {
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                    let on = picked.is_some_and(|p| p.0 == *id);
                    let p = ui.painter();
                    p.rect(rect, CornerRadius::same(3), if on { Color32::from_rgb(64, 50, 28) } else if response.is_pointer_button_down_on() { Color32::from_rgb(40, 34, 26) } else { Color32::from_rgb(22, 20, 17) }, Stroke::new(1.0, if on { GOLD } else { Color32::from_rgb(50, 44, 36) }), egui::StrokeKind::Inside);
                    p.with_clip_rect(Rect::from_min_max(rect.min, rect.max - vec2(if here.is_some() && tab == 0 { 158.0 } else { 108.0 }, 0.0))).text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, short(name, 40), FontId::proportional(13.0), Color32::from_rgb(240, 230, 210));
                    let cost = format!("{} adena", group_digits(*price));
                    p.text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, cost, FontId::proportional(11.5), if *price > adena { Color32::from_rgb(220, 90, 80) } else { GOLD });
                    if here.is_some() && tab == 0 {
                        p.text(rect.right_center() - vec2(110.0, 0.0), Align2::RIGHT_CENTER, format!("{:.0} m", distance / 50.0), FontId::proportional(10.0), Color32::from_gray(140));
                    }
                    if response.clicked() {
                        tapped = Some(*id);
                    }
                }
            });
            match picked {
                Some((_, name, price, _, _)) => {
                    let line = format!("{} adena · você tem {}", group_digits(price), group_digits(adena));
                    go = detail_bar(ui, None, name, &line, &["Teleportar"]).is_some();
                }
                None => hint(ui, "Toque num lugar e depois em Teleportar."),
            }
        });
        self.teleport_tab = tab;
        if let Some(id) = tapped {
            self.teleport_pick = Some(id);
        }
        if go && let Some((id, ..)) = picked {
            self.pending.push(HudOut::Net(NetCommand::ExRequestTeleport { id }));
            self.panel = Panel::None;
        }
        if closed {
            self.panel = Panel::None;
        }
    }

    /// Macros (Alt+R): the list with use / shortcut / edit / delete, and the editor — a name,
    /// a short label for the shortcut, and lines that are either text commands (/target
    /// name, /attack, //admin, chat) or skills.
    pub(super) fn macros_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let macros = view.world.macros.macros.clone();
        let mut closed_editor = false;
        let mut save = None;
        let mut action = None;
        let mut tapped = None;
        let active: Vec<(i32, i32)> = view.world.skills.iter().filter(|s| !s.passive).map(|s| (s.id, s.level)).collect();
        let skill_icons: Vec<Option<egui::TextureId>> = active.iter().map(|&(id, level)| self.icon(skill_icon_name(view.tables, id, level))).collect();
        let picked = self.macro_pick.and_then(|id| macros.iter().find(|m| m.id == id)).cloned();
        let mut editing = self.macro_edit.take();
        let list_icons: std::collections::HashMap<u8, Option<egui::TextureId>> = macros.iter().map(|m| m.icon).chain(editing.as_ref().map(|d| d.icon)).map(|i| (i, self.icon(Some(macro_icon_name(i))))).collect();
        let mut icon_picker = self.macro_icon_picker;
        let all_icons: Vec<Option<egui::TextureId>> = if icon_picker { (1..=MACRO_ICONS).map(|i| self.icon(Some(macro_icon_name(i)))).collect() } else { Vec::new() };
        let mut picker = self.macro_skill_picker;
        let closed = Self::framed_window(ctx, "m_win_macros", "Macros", screen, |ui| {
            if let Some(draft) = editing.as_mut() {
                ui.horizontal(|ui| {
                    // The icon, as on the PC: tap to choose another.
                    let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                    if let Some(Some(texture)) = list_icons.get(&draft.icon) {
                        ui.painter().image(*texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    outlined_text(ui.painter(), rect.center(), Align2::CENTER_CENTER, &draft.acronym, 10.0);
                    ui.painter().rect_stroke(rect, CornerRadius::same(3), Stroke::new(if icon_picker { 2.0 } else { 1.0 }, GOLD), egui::StrokeKind::Inside);
                    if response.clicked() {
                        icon_picker = !icon_picker;
                    }
                    ui.label(egui::RichText::new("Nome").size(12.0).color(GOLD));
                    ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width((ui.available_width() - 145.0).clamp(48.0, 150.0)).char_limit(12).font(FontId::proportional(14.0)));
                    ui.label(egui::RichText::new("Sigla").size(12.0).color(GOLD));
                    ui.add(egui::TextEdit::singleline(&mut draft.acronym).desired_width(42.0).char_limit(4).font(FontId::proportional(14.0)));
                });
                if icon_picker {
                    egui::ScrollArea::horizontal().id_salt("macro_icon_pick").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (k, texture) in all_icons.iter().enumerate() {
                                let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                                if let Some(texture) = texture {
                                    ui.painter().image(*texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                                }
                                if draft.icon == k as u8 + 1 {
                                    ui.painter().rect_stroke(rect, CornerRadius::same(3), Stroke::new(2.0, Color32::from_rgb(255, 200, 60)), egui::StrokeKind::Inside);
                                }
                                if response.clicked() {
                                    draft.icon = k as u8 + 1;
                                    icon_picker = false;
                                }
                            }
                        });
                    });
                }
                ui.add(egui::Separator::default().spacing(4.0));
                let list_h = ui.available_height() - if picker { 140.0 } else { 80.0 };
                let mut remove = None;
                egui::ScrollArea::vertical().id_salt("macro_lines").max_height(list_h.max(60.0)).auto_shrink([false, false]).show(ui, |ui| {
                    if draft.commands.is_empty() {
                        ui.label(egui::RichText::new("Sem linhas ainda. Toque em + Texto ou + Skill.").size(11.5).color(Color32::from_gray(160)));
                    }
                    for (i, command) in draft.commands.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("{}.", i + 1)).size(12.0).color(Color32::from_gray(150)));
                            if command.kind == 1 {
                                ui.label(egui::RichText::new(format!("Skill: {}", skill_name(view.tables, command.skill_id, 1))).size(13.0).color(Color32::from_rgb(200, 220, 255)));
                                ui.add_space((ui.available_width() - 40.0).max(0.0));
                            } else {
                                ui.add(egui::TextEdit::singleline(&mut command.command).desired_width(ui.available_width() - 44.0).hint_text("/target nome, /attack, //comando ou texto").font(FontId::proportional(13.0)));
                            }
                            if glyph_button(ui, Glyph::Close, vec2(34.0, 28.0)) {
                                remove = Some(i);
                            }
                        });
                    }
                });
                if let Some(i) = remove {
                    draft.commands.remove(i);
                }
                if picker {
                    egui::ScrollArea::horizontal().id_salt("macro_skill_pick").show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (k, &(id, _)) in active.iter().enumerate() {
                                if slot(ui, skill_icons[k], &skill_name(view.tables, id, 1), false).clicked() && draft.commands.len() < 12 {
                                    draft.commands.push(l2_net::game::packets::MacroCommand { index: 0, kind: 1, skill_id: id, shortcut_id: 0, command: String::new() });
                                    picker = false;
                                }
                            }
                        });
                    });
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if text_button(ui, "+ Texto", vec2(60.0, 32.0), false, PANEL) && draft.commands.len() < 12 {
                        draft.commands.push(l2_net::game::packets::MacroCommand { index: 0, kind: 3, skill_id: 0, shortcut_id: 0, command: String::new() });
                    }
                    if text_button(ui, "+ Skill", vec2(60.0, 32.0), picker, PANEL) {
                        picker = !picker;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if text_button(ui, "Salvar", vec2(60.0, 32.0), false, Color32::from_rgb(40, 90, 55)) {
                            save = Some(draft.clone());
                        }
                        if text_button(ui, "Cancelar", vec2(68.0, 32.0), false, PANEL) {
                            closed_editor = true;
                        }
                    });
                });
                return;
            }
            let list_h = ui.available_height() - 64.0;
            egui::ScrollArea::vertical().id_salt("macro_list").max_height(list_h.max(60.0)).auto_shrink([false, false]).show(ui, |ui| {
                if macros.is_empty() {
                    ui.label(egui::RichText::new("Nenhum macro. Toque em Novo para criar.").color(Color32::from_gray(160)));
                }
                for m in &macros {
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                    let on = picked.as_ref().is_some_and(|p| p.id == m.id);
                    let p = ui.painter();
                    p.rect(rect, CornerRadius::same(3), if on { Color32::from_rgb(64, 50, 28) } else { Color32::from_rgb(22, 20, 17) }, Stroke::new(1.0, if on { GOLD } else { Color32::from_rgb(50, 44, 36) }), egui::StrokeKind::Inside);
                    let badge = Rect::from_min_size(rect.min + vec2(5.0, 5.0), vec2(30.0, 30.0));
                    match list_icons.get(&m.icon).copied().flatten() {
                        Some(texture) => {
                            p.image(texture, badge, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                        None => {
                            p.rect(badge, CornerRadius::same(3), Color32::from_rgb(60, 44, 20), Stroke::new(1.0, GOLD), egui::StrokeKind::Inside);
                        }
                    }
                    outlined_text(p, badge.center(), Align2::CENTER_CENTER, &short(&m.acronym, 4), 10.5);
                    p.text(pos2(badge.right() + 10.0, rect.center().y), Align2::LEFT_CENTER, short(&m.name, 30), FontId::proportional(13.5), Color32::from_rgb(240, 230, 210));
                    p.text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, format!("{} linha(s)", m.commands.len()), FontId::proportional(10.5), Color32::from_gray(150));
                    if response.clicked() {
                        tapped = Some(m.id);
                    }
                }
            });
            ui.add(egui::Separator::default().spacing(4.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let button_w = ((ui.available_width() - 12.0) / 5.0).min(70.0);
                if text_button(ui, "Novo", vec2(button_w, 34.0), false, Color32::from_rgb(40, 90, 55)) {
                    action = Some(0);
                }
                if picked.is_some() {
                    for (i, label) in ["Usar", "Atalho", "Editar", "Apagar"].iter().enumerate() {
                        if text_button(ui, label, vec2(button_w, 34.0), false, if i == 3 { Color32::from_rgb(110, 34, 28) } else { PANEL }) {
                            action = Some(i + 1);
                        }
                    }
                }
            });
        });
        self.macro_skill_picker = picker;
        self.macro_icon_picker = icon_picker;
        if let Some(id) = tapped {
            self.macro_pick = Some(id);
        }
        if let Some(mut draft) = save {
            draft.commands.retain(|c| c.kind != 3 || !c.command.trim().is_empty());
            for (i, command) in draft.commands.iter_mut().enumerate() {
                command.index = i as u8 + 1;
            }
            if draft.name.trim().is_empty() {
                draft.name = "Macro".into();
            }
            if draft.acronym.trim().is_empty() {
                draft.acronym = draft.name.chars().take(2).collect::<String>().to_uppercase();
            }
            self.pending.push(HudOut::Net(NetCommand::MakeMacro(Box::new(draft))));
            editing = None;
        }
        if closed_editor {
            editing = None;
        }
        match (action, picked) {
            (Some(0), _) => editing = Some(l2_net::game::packets::Macro { id: 0, name: String::new(), description: String::new(), acronym: String::new(), icon: 1, commands: Vec::new() }),
            (Some(1), Some(m)) => self.run_macro(view, m.id),
            (Some(2), Some(m)) => self.add_shortcut(view, 4, m.id, 0),
            (Some(3), Some(m)) => editing = Some(m),
            (Some(4), Some(m)) => {
                self.pending.push(HudOut::Net(NetCommand::DeleteMacro { id: m.id }));
                self.macro_pick = None;
            }
            _ => {}
        }
        self.macro_edit = editing;
        if self.macro_edit.is_none() {
            self.macro_icon_picker = false;
        }
        if closed {
            self.macro_edit = None;
            self.panel = Panel::None;
        }
    }

    /// Runs a macro the way the PC client does, on the client: each line in turn.
    pub(super) fn run_macro(&mut self, view: &MobileView, id: i32) {
        let Some(m) = view.world.macros.macros.iter().find(|m| m.id == id).cloned() else { return };
        for command in &m.commands {
            match command.kind {
                1 => self.pending.push(HudOut::Net(NetCommand::UseSkill { skill_id: command.skill_id, ctrl: self.ctrl, shift: self.shift })),
                2 => self.use_action(view, command.skill_id),
                3 => self.run_text(view, &command.command),
                5 => {
                    if let Some(item) = view.world.inventory.items.iter().find(|i| i.item_id == command.skill_id || i.object_id == command.skill_id) {
                        self.pending.push(HudOut::Net(NetCommand::UseItem { object_id: item.object_id, ctrl: false }));
                    }
                }
                _ => {}
            }
        }
    }

    /// One text line of a macro: the slash commands the phone knows, //admin, or chat.
    fn run_text(&mut self, view: &MobileView, line: &str) {
        let line = line.trim();
        let (word, rest) = line.split_once(' ').map_or((line, ""), |(w, r)| (w, r.trim()));
        match word.to_ascii_lowercase().as_str() {
            "" => {}
            w if w.starts_with("//") => self.pending.push(HudOut::Net(NetCommand::BypassBuildCmd { command: line[2..].trim().to_string() })),
            "/target" => {
                if let Some(entity) = view.world.entities.values().find(|e| e.name.eq_ignore_ascii_case(rest)) {
                    let origin = view.world.me.as_ref().map_or([0; 3], |me| [me.position.x as i32, me.position.y as i32, me.position.z as i32]);
                    self.pending.push(HudOut::Net(NetCommand::Action { object_id: entity.object_id, origin, shift: false }));
                }
            }
            "/attack" => self.pending.push(HudOut::Button(crate::touch_hud::Button::Attack)),
            "/pickup" => self.pending.push(HudOut::Button(crate::touch_hud::Button::Pickup)),
            "/nexttarget" | "/targetnext" => self.pending.push(HudOut::Button(crate::touch_hud::Button::Target)),
            "/sit" => self.pending.push(HudOut::Net(NetCommand::ChangeWaitType { standing: false })),
            "/stand" => self.pending.push(HudOut::Net(NetCommand::ChangeWaitType { standing: true })),
            "/useskill" => {
                if let Some(skill) = view.world.skills.iter().find(|s| skill_name(view.tables, s.id, s.level).eq_ignore_ascii_case(rest)) {
                    self.pending.push(HudOut::Net(NetCommand::UseSkill { skill_id: skill.id, ctrl: self.ctrl, shift: self.shift }));
                }
            }
            "/cancel" => self.pending.push(HudOut::Net(NetCommand::TargetCancel)),
            _ => self.pending.push(HudOut::Net(NetCommand::Say { text: line.to_string(), kind: 0, target: String::new() })),
        }
    }

    /// Alt+U: the quests in progress, by the names in `QuestName`.
    pub(super) fn quests_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let mut tab = 0;
        let closed = Self::framed_window(ctx, "m_win_quests", "Missões", screen, |ui| {
            game_tabs(ui, "quests", &mut tab, &["Em andamento"]);
            egui::ScrollArea::vertical().id_salt("quest_list").auto_shrink([false, false]).show(ui, |ui| {
                let quests = &view.world.windows.quests;
                if quests.is_empty() {
                    ui.label(egui::RichText::new("Nenhuma missão em andamento.").color(Color32::from_gray(160)));
                }
                for quest in quests {
                    let name = view
                        .tables
                        .and_then(|t| t.questname.iter().filter(|((id, _), _)| *id == quest.quest_id).min_by_key(|((_, level), _)| *level).map(|(_, q)| q.title.clone()))
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| format!("Missão {}", quest.quest_id));
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(24, 21, 17));
                    p.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, short(&name, 48), FontId::proportional(13.0), Color32::from_rgb(240, 230, 210));
                    p.text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, format!("etapa {}", quest.cond), FontId::proportional(11.0), Color32::from_gray(160));
                }
            });
        });
        if closed {
            self.panel = Panel::None;
        }
    }

    /// Alt+N: what the client knows of the player's clan.
    pub(super) fn clan_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        let closed = Self::framed_window(ctx, "m_win_clan", "Clã", screen, |ui| {
            let mut tab = 0;
            game_tabs(ui, "clan", &mut tab, &["Informações"]);
            match view.world.pledge.as_ref().filter(|p| p.clan_id != 0) {
                Some(pledge) => {
                    let record = view.world.pledges.get(&pledge.clan_id);
                    let name = record.map(|r| r.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("nº {}", pledge.clan_id));
                    ui.label(egui::RichText::new(format!("Clã  {name}")).size(15.0).color(GOLD));
                    if let Some(ally) = record.map(|r| r.ally_name.clone()).filter(|n| !n.is_empty()) {
                        ui.label(egui::RichText::new(format!("Aliança  {ally}")).size(12.0).color(Color32::from_gray(190)));
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("A lista de membros ainda não chega neste app.").size(11.0).color(Color32::from_gray(150)));
                }
                None => {
                    ui.label(egui::RichText::new("Você não está em um clã.").size(14.0).color(Color32::from_gray(200)));
                }
            }
        });
        if closed {
            self.panel = Panel::None;
        }
    }

    /// Alt+M: a big radar of what is around, with the same zoom as the minimap.
    pub(super) fn map_window(&mut self, ctx: &egui::Context, view: &MobileView, screen: Rect) {
        // Closest: a town's streets; farthest: the whole continent in the window, as the PC's.
        const MIN_RANGE: f32 = 3_000.0;
        const REGION: f32 = 32_768.0;
        let max_range = super::world_map_extent().max_elem() / 2.0;
        let mut zoom = 1.0f32;
        let mut recenter = false;
        let range = self.map_range.clamp(MIN_RANGE, max_range);
        // The PC's map window, wide as a phone is: three sizes, the largest the whole screen.
        let (map_width, map_height) = match self.map_size {
            0 => (screen.width() * 0.62, screen.height() * 0.72),
            1 => (screen.width() * 0.82, screen.height() * 0.88),
            _ => (screen.width() - 16.0, screen.height() - 16.0),
        };
        let mut size_step = 0i8;
        let mut find_party = false;
        let mut find_target = false;
        let mut toggle_raids = false;
        let closed = Self::framed_window_sized(ctx, "m_win_map", "Mapa", screen, map_width, map_height, |ui| {
            let Some(me) = view.world.me.as_ref() else { return };
            let me_xy = vec2(me.position.x, me.position.y);
            let region_of = |x: f32, y: f32| ((x / REGION).floor() as i32 + 20, (y / REGION).floor() as i32 + 18);
            // The top line: where you are, or where the finger is, and the raid boss switch.
            let top = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover()).0;
            let bar_h = 34.0;
            let field_size = vec2(ui.available_width(), (ui.available_height() - bar_h - 6.0).max(80.0));
            let (field, response) = ui.allocate_exact_size(field_size, Sense::click_and_drag());
            let scale = field.height() / 2.0 / range;
            // Dragging moves the map; two fingers zoom it; a double tap brings you back.
            if response.dragged() {
                self.map_pan -= response.drag_delta() / scale;
            }
            if response.hovered() {
                let pinch = ui.input(|i| i.zoom_delta());
                if pinch != 1.0 {
                    zoom = 1.0 / pinch;
                }
            }
            if response.double_clicked() {
                recenter = true;
            }
            let (origin, extent) = (super::world_map_origin(), super::world_map_extent());
            let middle = (me_xy + self.map_pan).clamp(origin, origin + extent);
            self.map_pan = middle - me_xy;
            let center = field.center();
            let at = |x: f32, y: f32| center + (vec2(x, y) - middle) * scale;
            let world_at = |pos: Pos2| middle + (pos - center) / scale;
            let p = ui.painter().with_clip_rect(field);
            p.rect_filled(field, CornerRadius::same(3), Color32::from_rgb(16, 26, 22));
            self.paint_world_map(&p, field, middle, scale);
            // The PC's grid, one square per region, numbered along the top and the left.
            let grid = Stroke::new(1.0, Color32::from_rgba_unmultiplied(40, 30, 10, 70));
            let (left, top_world) = (world_at(field.left_top()), world_at(field.left_top()));
            let (right, bottom) = (world_at(field.right_bottom()), world_at(field.right_bottom()));
            let step = if REGION * scale < 26.0 { 2 } else { 1 };
            let mut gx = (left.x / REGION).ceil() as i32;
            while (gx as f32) * REGION <= right.x {
                let x = at(gx as f32 * REGION, 0.0).x;
                p.line_segment([pos2(x, field.top()), pos2(x, field.bottom())], grid);
                if (gx + 20) % step == 0 {
                    p.text(pos2(x + 2.0 + REGION * scale / 2.0, field.top() + 2.0), Align2::CENTER_TOP, (gx + 20).to_string(), FontId::proportional(9.0), Color32::from_rgba_unmultiplied(40, 25, 5, 200));
                }
                gx += 1;
            }
            let mut gy = (top_world.y / REGION).ceil() as i32;
            while (gy as f32) * REGION <= bottom.y {
                let y = at(0.0, gy as f32 * REGION).y;
                p.line_segment([pos2(field.left(), y), pos2(field.right(), y)], grid);
                if (gy + 18) % step == 0 {
                    p.text(pos2(field.left() + 3.0, y + REGION * scale / 2.0), Align2::LEFT_CENTER, (gy + 18).to_string(), FontId::proportional(9.0), Color32::from_rgba_unmultiplied(40, 25, 5, 200));
                }
                gy += 1;
            }
            // As the PC's map: no creatures, only you, your party, the target when asked and,
            // when switched on, the raid bosses.
            if self.map_raids {
                let names = range < 60_000.0;
                for raid in view.tables.map(|t| t.raids.as_slice()).unwrap_or_default() {
                    let spot = at(raid.position[0], raid.position[1]);
                    if !field.contains(spot) {
                        continue;
                    }
                    let diamond = vec![spot + vec2(0.0, -5.0), spot + vec2(5.0, 0.0), spot + vec2(0.0, 5.0), spot + vec2(-5.0, 0.0)];
                    p.add(egui::Shape::convex_polygon(diamond, Color32::from_rgb(255, 140, 50), Stroke::new(1.0, Color32::BLACK)));
                    if names {
                        let name = view.tables.and_then(|t| t.npcname.get(&raid.npc_id)).map(|n| n.name.clone()).unwrap_or_default();
                        let label = format!("{name} ({})", raid.level);
                        p.text(spot + vec2(8.0, 1.0), Align2::LEFT_CENTER, &label, FontId::proportional(10.0), Color32::BLACK);
                        p.text(spot + vec2(7.0, 0.0), Align2::LEFT_CENTER, &label, FontId::proportional(10.0), Color32::from_rgb(255, 200, 130));
                    }
                }
            }
            for (object_id, position) in view.world.party.positions.iter() {
                if *object_id == me.object_id {
                    continue;
                }
                let spot = at(position[0] as f32, position[1] as f32);
                if field.contains(spot) {
                    p.circle_filled(spot, 5.5, Color32::BLACK);
                    p.circle_filled(spot, 4.2, Color32::from_rgb(90, 150, 255));
                }
            }
            if self.map_target
                && let Some(target) = view.world.target.and_then(|id| view.world.entity(id))
            {
                let spot = at(target.position.x, target.position.y);
                p.circle_stroke(spot, 7.0, Stroke::new(2.5, Color32::BLACK));
                p.circle_stroke(spot, 7.0, Stroke::new(1.5, Color32::from_rgb(255, 70, 60)));
                p.line_segment([spot - vec2(10.0, 0.0), spot + vec2(10.0, 0.0)], Stroke::new(1.5, Color32::from_rgb(255, 70, 60)));
                p.line_segment([spot - vec2(0.0, 10.0), spot + vec2(0.0, 10.0)], Stroke::new(1.5, Color32::from_rgb(255, 70, 60)));
            }
            // You: a triangle pointing where you face, with a soft halo so it is seen at once.
            let mine = at(me_xy.x, me_xy.y);
            let angle = me.heading as f32 / 65536.0 * std::f32::consts::TAU;
            let (dir, side) = (vec2(angle.cos(), angle.sin()), vec2(-angle.sin(), angle.cos()));
            p.circle_filled(mine, 13.0, Color32::from_rgba_unmultiplied(255, 240, 150, 50));
            let arrow = vec![mine + dir * 10.0, mine - dir * 7.0 + side * 7.0, mine - dir * 3.0, mine - dir * 7.0 - side * 7.0];
            p.add(egui::Shape::convex_polygon(arrow, Color32::from_rgb(255, 235, 120), Stroke::new(1.5, Color32::BLACK)));
            ui.painter().rect_stroke(field, CornerRadius::same(3), Stroke::new(1.5, EDGE), egui::StrokeKind::Inside);
            // Top line: the finger's spot while it rests on the map, else yours.
            let finger = response.interact_pointer_pos().or(response.hover_pos()).filter(|_| response.is_pointer_button_down_on());
            let (spot, who) = match finger {
                Some(pos) => (world_at(pos), "Dedo"),
                None => (me_xy, "Você"),
            };
            let (rx, ry) = region_of(spot.x, spot.y);
            ui.painter().text(top.left_center(), Align2::LEFT_CENTER, format!("{who}: região {rx}_{ry}   {:.0}, {:.0}", spot.x, spot.y), FontId::proportional(12.0), Color32::from_gray(215));
            let raid_rect = Rect::from_min_size(pos2(top.right() - 110.0, top.top()), vec2(110.0, top.height()));
            let raid = ui.interact(raid_rect, egui::Id::new("m_map_raids"), Sense::click());
            ui.painter().rect(raid_rect, CornerRadius::same(3), if self.map_raids { Color32::from_rgb(120, 70, 20) } else { PANEL }, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
            ui.painter().text(raid_rect.center(), Align2::CENTER_CENTER, "Raid Boss", FontId::proportional(12.0), Color32::WHITE);
            if raid.clicked() {
                toggle_raids = true;
            }
            if let Some(note) = &self.map_note {
                ui.painter().text(pos2(raid_rect.left() - 8.0, top.center().y), Align2::RIGHT_CENTER, note, FontId::proportional(11.0), Color32::from_rgb(255, 200, 120));
            }
            // The PC's buttons along the bottom.
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let w = ((ui.available_width() - 6.0 * 6.0) / 7.0).max(40.0);
                if text_button(ui, "Minha posição", vec2(w, bar_h - 4.0), false, PANEL) {
                    recenter = true;
                }
                if text_button(ui, "Party", vec2(w, bar_h - 4.0), false, PANEL) {
                    find_party = true;
                }
                if text_button(ui, "Alvo", vec2(w, bar_h - 4.0), self.map_target, PANEL) {
                    find_target = true;
                }
                if text_button(ui, "Aproximar", vec2(w, bar_h - 4.0), false, PANEL) {
                    zoom = 1.0 / 1.6;
                }
                if text_button(ui, "Afastar", vec2(w, bar_h - 4.0), false, PANEL) {
                    zoom = 1.6;
                }
                if text_button(ui, "Menor", vec2(w, bar_h - 4.0), false, PANEL) {
                    size_step = -1;
                }
                if text_button(ui, "Maior", vec2(w, bar_h - 4.0), false, PANEL) {
                    size_step = 1;
                }
            });
        });
        self.map_range = (range * zoom).clamp(MIN_RANGE, max_range);
        self.map_size = (self.map_size as i8 + size_step).clamp(0, 2) as u8;
        if toggle_raids {
            self.map_raids = !self.map_raids;
        }
        if recenter {
            self.map_pan = Vec2::ZERO;
            self.map_note = None;
        }
        let me = view.world.me.as_ref();
        if find_target {
            match (view.world.target.and_then(|id| view.world.entity(id)), me) {
                (Some(target), Some(me)) => {
                    self.map_target = true;
                    self.map_pan = vec2(target.position.x - me.position.x, target.position.y - me.position.y);
                    self.map_note = None;
                }
                _ => {
                    self.map_target = false;
                    self.map_note = Some("Nenhum alvo selecionado.".into());
                }
            }
        }
        if find_party {
            let members: Vec<[i32; 3]> = view.world.party.positions.iter().filter(|(id, _)| Some(**id) != me.map(|m| m.object_id)).map(|(_, p)| *p).collect();
            match (members.is_empty(), me) {
                (false, Some(me)) => {
                    self.party_pick = (self.party_pick + 1) % members.len();
                    let p = members[self.party_pick];
                    self.map_pan = vec2(p[0] as f32 - me.position.x, p[1] as f32 - me.position.y);
                    self.map_range = self.map_range.min(20_000.0);
                    self.map_note = None;
                }
                _ => self.map_note = Some("Você não está em uma party.".into()),
            }
        }
        if closed {
            self.panel = Panel::None;
            self.map_note = None;
            self.map_target = false;
        }
    }

    /// Alt+X, like the PC client's: a narrow column of the client's own icons.
    pub(super) fn system_window(&mut self, ctx: &egui::Context, screen: Rect) {
        const ENTRIES: [(&str, &str); 7] = [
            ("Comunidade (Alt+B)", "L2UI_CT1.SystemMenuWnd.SystemMenuWnd_df_Board"),
            ("Macro (Alt+R)", "L2UI_CT1.SystemMenuWnd.SystemMenuWnd_df_Macro"),
            ("Ajuda", "L2UI_CT1.SystemMenuWnd.SystemMenuWnd_df_Help"),
            ("Petição", "L2UI_CT1.SystemMenuWnd.SystemMenuWnd_df_Petition"),
            ("Opções", "L2UI_CT1.SystemMenuWnd.SystemMenuWnd_df_Option"),
            ("Reiniciar", "L2UI_CT1.SystemMenuWnd.SystemMenuWnd_df_ReStart"),
            ("Sair do jogo", "L2UI_CT1.SystemMenuWnd.SystemMenuWnd_df_Exit"),
        ];
        let icons: Vec<Option<egui::TextureId>> = ENTRIES.iter().map(|e| self.icon(Some(e.1.to_string()))).collect();
        let mut chosen = None;
        let closed = Self::framed_window(ctx, "m_win_system", "Menu do sistema", screen, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (i, (label, _)) in ENTRIES.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                let p = ui.painter();
                if response.is_pointer_button_down_on() {
                    p.rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(70, 56, 32));
                }
                let icon = Rect::from_min_size(rect.min + vec2(2.0, 3.0), vec2(32.0, 32.0));
                match icons[i] {
                    Some(texture) => {
                        // The art fills the top left 34 of the 64 pixels.
                        p.image(texture, icon, Rect::from_min_max(pos2(0.0, 0.0), pos2(34.0 / 64.0, 34.0 / 64.0)), Color32::WHITE);
                    }
                    None => {
                        p.rect_filled(icon, CornerRadius::same(4), Color32::from_rgb(40, 34, 26));
                    }
                }
                p.text(pos2(icon.right() + 10.0, rect.center().y), Align2::LEFT_CENTER, *label, FontId::proportional(14.0), Color32::from_rgb(240, 230, 210));
                if response.clicked() {
                    chosen = Some(i);
                }
            }
        });
        match chosen {
            Some(0) => {
                self.pending.push(HudOut::Net(NetCommand::ShowBoard));
                self.panel = Panel::None;
            }
            Some(1) => self.open_panel(Panel::Macros),
            Some(2) => {
                self.pending.push(HudOut::ShowHelp);
                self.panel = Panel::None;
            }
            Some(3) => self.open_panel(Panel::Petition),
            Some(4) => self.open_panel(Panel::Options),
            Some(5 | 6) if self.fighting => {
                // As on the PC: no leaving while fighting.
                self.toast(ctx, "Você não pode sair durante a batalha.");
                self.panel = Panel::None;
            }
            Some(5) => {
                self.pending.push(HudOut::Net(NetCommand::Restart));
                self.panel = Panel::None;
            }
            Some(_) => {
                self.confirm_quit = true;
                self.panel = Panel::None;
            }
            None if closed => self.panel = Panel::None,
            None => {}
        }
    }

    /// The phone's options: the HUD editor and the padlock.
    pub(super) fn options_window(&mut self, ctx: &egui::Context, screen: Rect) {
        let mut chosen = None;
        let locked = !self.layout.show_system_bars;
        let system_box = !self.layout.hide_system_box;
        let graphics = format!("Gráficos: {}", super::graphics_label(self.layout.graphics));
        let speed = format!("Câmera: {:.0}%", self.camera_sensitivity() * 100.0);
        let pages = self.auto_pages().count_ones();
        let walk = match self.layout.walk_mode {
            1 => "Modo de andar: só joystick",
            2 => "Modo de andar: só toque na tela",
            _ => "Modo de andar: toque na tela + joystick",
        };
        let auto = if pages == 1 { "Auto usa: página 1".to_string() } else { format!("Auto usa: páginas 1 a {pages}") };
        let closed = Self::framed_window(ctx, "m_win_options", "Opções", screen, |ui| {
            let entries = [
                ("Editar HUD", "mover e redimensionar cada parte".to_string()),
                (if locked { "Tela cheia: travada" } else { "Tela cheia: solta" }, "barras do celular".to_string()),
                (if system_box { "Msg. do sistema: ligadas" } else { "Msg. do sistema: desligadas" }, "caixinha acima do chat".to_string()),
                (graphics.as_str(), "toque: baixa · média · alta".to_string()),
                (speed.as_str(), "toque: giro ao arrastar o dedo".to_string()),
                (auto.as_str(), "skills que o Auto usa, na ordem dos atalhos".to_string()),
                (walk, "toque: troca entre toque + joystick, só toque e só joystick".to_string()),
            ];
            // One entry per row keeps the descriptions legible at Status width.
            let column = ui.available_width();
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), entries.len() as f32 * 46.0), Sense::hover());
            for (i, (label, line)) in entries.iter().enumerate() {
                let rect = Rect::from_min_size(area.min + vec2(0.0, i as f32 * 46.0), vec2(column, 42.0));
                let response = ui.interact(rect, egui::Id::new(("m_options", i)), Sense::click());
                let p = ui.painter();
                let down = response.is_pointer_button_down_on();
                p.rect(rect, CornerRadius::same(5), if down { Color32::from_rgb(70, 56, 32) } else { Color32::from_rgb(24, 21, 17) }, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
                let p = p.with_clip_rect(rect);
                p.text(rect.left_top() + vec2(8.0, 5.0), Align2::LEFT_TOP, *label, FontId::proportional(12.5), Color32::from_rgb(240, 230, 210));
                p.text(rect.left_bottom() + vec2(8.0, -5.0), Align2::LEFT_BOTTOM, line, FontId::proportional(9.0), Color32::from_gray(150));
                if response.clicked() {
                    chosen = Some(i);
                }
            }
        });
        match chosen {
            Some(0) => self.start_editing(),
            Some(1) => self.toggle_lock(),
            Some(choice @ 2..=6) => {
                match choice {
                    6 => {
                        // Toque + joystick → só toque → só joystick → …
                        self.layout.walk_mode = match self.layout.walk_mode { 0 => 2, 2 => 1, _ => 0 };
                        let text = match self.layout.walk_mode {
                            1 => "Agora você anda só pelo joystick",
                            2 => "Agora você anda só tocando no chão",
                            _ => "Agora você anda tocando no chão ou pelo joystick",
                        };
                        self.toast(ctx, text);
                    }
                    5 => {
                        // 1 → 1–2 → 1–3 → 1–4 → 1–5 → 1.
                        let n = self.auto_pages().count_ones() % 5 + 1;
                        self.layout.auto_pages = (1u16 << n) - 1;
                        self.toast(ctx, &format!("Auto usa as skills das páginas 1 a {n}"));
                    }
                    2 => self.layout.hide_system_box = !self.layout.hide_system_box,
                    3 => {
                        // Baixa → Média → Alta → Baixa.
                        self.layout.graphics = match self.layout.graphics {
                            1 => 0,
                            0 => 2,
                            _ => 1,
                        };
                        self.pending.push(HudOut::Graphics(self.layout.graphics));
                    }
                    4 => {
                        let now = if self.layout.camera_speed == 0 { 100 } else { self.layout.camera_speed };
                        let at = super::CAMERA_SPEEDS.iter().position(|s| *s == now).unwrap_or(2);
                        self.layout.camera_speed = super::CAMERA_SPEEDS[(at + 1) % super::CAMERA_SPEEDS.len()];
                    }
                    _ => {}
                }
                if let Some(path) = &self.layout_path {
                    let _ = self.layout.save(path);
                }
            }
            Some(_) => {}
            None if closed => self.panel = Panel::None,
            None => {}
        }
    }

    /// A petition to the GMs, as the PC's Petition window sends it.
    pub(super) fn petition_window(&mut self, ctx: &egui::Context, screen: Rect) {
        let mut send = false;
        let mut text = std::mem::take(&mut self.petition_text);
        let closed = Self::framed_window(ctx, "m_win_petition", "Petição", screen, |ui| {
            ui.label(egui::RichText::new("Escreva o que aconteceu; um GM recebe e responde no chat.").size(11.5).color(Color32::from_gray(180)));
            ui.add(egui::TextEdit::multiline(&mut text).desired_rows(4).desired_width(f32::INFINITY).char_limit(255).font(FontId::proportional(14.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if text_button(ui, "Enviar", vec2(90.0, 34.0), false, Color32::from_rgb(40, 90, 55)) && !text.trim().is_empty() {
                    send = true;
                }
            });
        });
        if send {
            self.pending.push(HudOut::Net(NetCommand::Petition { content: text.trim().to_string(), kind: 1 }));
            text.clear();
            self.panel = Panel::None;
        }
        self.petition_text = text;
        if closed {
            self.panel = Panel::None;
        }
    }
}

const ADENA_ID: i32 = 57;

/// One place on the doll: where it is drawn (in the slot art's pixels, the gap above the
/// bottom row closed), the art cell with its ghost icon, and the body parts it takes.
const PAPERDOLL_W: f32 = 220.0;
const PAPERDOLL_H: f32 = 352.0;

struct DollPlace {
    at: (f32, f32),
    art: Option<(f32, f32)>,
    parts: &'static [u32],
}


/// `Inventory_DF_EquipSlot_Classic`: hair, head, hair 2; gloves, chest, boots; cloak, legs,
/// belt; weapon and shield; earrings and brooch; rings and necklace; bracelets and talisman.
const PAPERDOLL: [DollPlace; 19] = [
    DollPlace { at: (36.0, 8.0), art: Some((42.0, 30.0)), parts: &[0x0001_0000, 0x0008_0000] },
    DollPlace { at: (93.0, 8.0), art: Some((99.0, 30.0)), parts: &[0x0040] },
    DollPlace { at: (150.0, 8.0), art: Some((156.0, 30.0)), parts: &[0x0004_0000] },
    DollPlace { at: (36.0, 54.0), art: Some((42.0, 78.0)), parts: &[0x0200] },
    DollPlace { at: (93.0, 54.0), art: Some((99.0, 78.0)), parts: &[0x0400, 0x8000, 0x0002_0000] },
    DollPlace { at: (150.0, 54.0), art: Some((156.0, 78.0)), parts: &[0x1000] },
    DollPlace { at: (36.0, 100.0), art: Some((42.0, 126.0)), parts: &[0x2000] },
    DollPlace { at: (93.0, 100.0), art: Some((99.0, 126.0)), parts: &[0x0800] },
    DollPlace { at: (150.0, 100.0), art: Some((156.0, 126.0)), parts: &[0x1000_0000] },
    DollPlace { at: (64.0, 148.0), art: Some((65.0, 174.0)), parts: &[0x0080, 0x4000] },
    DollPlace { at: (122.0, 148.0), art: None, parts: &[0x0100] },
    DollPlace { at: (22.0, 198.0), art: Some((28.0, 226.0)), parts: &[0x0004, 0x0006] },
    DollPlace { at: (93.0, 198.0), art: Some((99.0, 226.0)), parts: &[0x0002, 0x0006] },
    DollPlace { at: (164.0, 198.0), art: Some((170.0, 226.0)), parts: &[0x2000_0000] },
    DollPlace { at: (22.0, 244.0), art: Some((28.0, 274.0)), parts: &[0x0020, 0x0030] },
    DollPlace { at: (93.0, 244.0), art: Some((99.0, 274.0)), parts: &[0x0010, 0x0030] },
    DollPlace { at: (164.0, 244.0), art: Some((170.0, 274.0)), parts: &[0x0008] },
    DollPlace { at: (27.0, 300.0), art: Some((33.0, 391.0)), parts: &[0x0020_0000] },
    DollPlace { at: (158.0, 300.0), art: Some((164.0, 391.0)), parts: &[0x0010_0000] },
];

/// What is worn in each doll place, from each equipped item's body part. A pair (both
/// earrings or rings) fills the first free of its two places.
fn worn_slots(items: &[l2_net::game::packets::InventoryItem]) -> Vec<Option<l2_net::game::packets::InventoryItem>> {
    let mut worn: Vec<Option<l2_net::game::packets::InventoryItem>> = vec![None; PAPERDOLL.len()];
    for item in items.iter().filter(|i| i.equipped) {
        let part = item.body_part as u32;
        let free = PAPERDOLL.iter().enumerate().find(|(k, place)| place.parts.contains(&part) && worn[*k].is_none()).map(|(k, _)| k);
        let any = PAPERDOLL.iter().position(|place| place.parts.contains(&part));
        if let Some(k) = free.or(any) {
            worn[k] = Some(item.clone());
        }
    }
    worn
}

/// Materials, recipes, dyes and crops (`EtcItemgrp` families 6, 7, 12 and 13–17).
fn is_material(tables: Option<&DatTables>, item_id: i32) -> bool {
    tables.and_then(|t| t.etcitemgrp.get(&(item_id as u32))).is_some_and(|item| matches!(item.family, 6 | 7 | 12 | 13..=17))
}

/// Potions, scrolls, shots, arrows and the like — what a tap uses up — by the `family`
/// column of `EtcItemgrp` (1 arrow, 2 potion, 3–5 scrolls, 19–21 and 23 on: lures, blessed
/// scrolls, elixirs, bolts…). Anything else that is not a material goes to "Outros".
fn is_consumable(tables: Option<&DatTables>, item_id: i32) -> bool {
    tables.and_then(|t| t.etcitemgrp.get(&(item_id as u32))).is_some_and(|item| matches!(item.family, 1..=5 | 19..=21 | 23..=40))
}

/// A small bin drawn with lines, when the client has no bin icon.
fn draw_bin(p: &egui::Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    p.line_segment([c + vec2(-8.0, -7.0), c + vec2(8.0, -7.0)], stroke);
    p.line_segment([c + vec2(-3.0, -10.0), c + vec2(3.0, -10.0)], stroke);
    p.line_segment([c + vec2(-6.0, -6.0), c + vec2(-5.0, 9.0)], stroke);
    p.line_segment([c + vec2(6.0, -6.0), c + vec2(5.0, 9.0)], stroke);
    p.line_segment([c + vec2(-5.0, 9.0), c + vec2(5.0, 9.0)], stroke);
    p.line_segment([c + vec2(0.0, -4.0), c + vec2(0.0, 7.0)], stroke);
}

/// Crystal grade: 0 none, 1 D … 5 S (Classic has no R).
fn item_grade(tables: Option<&DatTables>, item_id: i32) -> i32 {
    tables.and_then(|t| t.item_grade(item_id as u32)).unwrap_or(0).clamp(0, 5)
}

/// The grade letter in the icon's bottom-left corner, in the grade's colour.
fn grade_badge(p: &egui::Painter, rect: Rect, grade: i32) {
    let (letter, color) = match grade {
        1 => ("D", Color32::from_rgb(120, 200, 110)),
        2 => ("C", Color32::from_rgb(90, 170, 230)),
        3 => ("B", Color32::from_rgb(200, 120, 230)),
        4 => ("A", Color32::from_rgb(240, 90, 80)),
        5 => ("S", Color32::from_rgb(255, 200, 60)),
        _ => return,
    };
    let at = rect.left_bottom() + vec2(3.0, -1.0);
    for d in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] {
        p.text(at + d, Align2::LEFT_BOTTOM, letter, FontId::proportional(10.0), Color32::BLACK);
    }
    p.text(at, Align2::LEFT_BOTTOM, letter, FontId::proportional(10.0), color);
}

fn compact_count(count: i32) -> String {
    match count {
        c if c >= 10_000_000 => format!("{}M", c / 1_000_000),
        c if c >= 100_000 => format!("{}k", c / 1_000),
        c => c.to_string(),
    }
}

fn group_digits(value: i32) -> String {
    let digits = value.abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    if value < 0 { format!("-{out}") } else { out }
}

/// `ActionName` descriptions carry colour codes and line breaks the bar can't show.
pub(super) fn strip_desc(desc: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for c in desc.replace("\\n", " ").chars() {
        match c {
            '<' => skip = true,
            '>' => skip = false,
            '\\' | '\n' | '\r' => out.push(' '),
            c if !skip => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_adena_read_like_the_client() {
        assert_eq!(compact_count(12), "12");
        assert_eq!(compact_count(250_000), "250k");
        assert_eq!(group_digits(1_234_567), "1.234.567");
        assert_eq!(strip_desc("Sits down.\\nStands up."), "Sits down. Stands up.");
    }
}

/// A tappable amount: the number in a box that opens the number pad.
fn amount_box(ui: &mut egui::Ui, amount: i32, size: Vec2) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect(rect, CornerRadius::same(3), Color32::from_rgb(8, 8, 8), Stroke::new(1.0, GOLD), egui::StrokeKind::Inside);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, group_digits(amount), FontId::proportional(14.0), Color32::WHITE);
    response.clicked()
}

impl MobileHud {
    /// The number pad for typing a shop amount.
    pub(super) fn shop_keypad(&mut self, ctx: &egui::Context, screen: Rect) {
        let Some((kind, item, mut digits)) = self.keypad.take() else { return };
        let size = vec2(250.0, 300.0);
        let mut done: Option<bool> = None;
        egui::Area::new(egui::Id::new("m_keypad")).fixed_pos(screen.center() - size / 2.0).order(egui::Order::Tooltip).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::click());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(6), Color32::from_rgba_unmultiplied(14, 12, 10, 248));
            gold_outline(p, rect);
            p.text(pos2(rect.center().x, rect.top() + 16.0), Align2::CENTER_CENTER, "Quantidade", FontId::proportional(13.0), GOLD);
            let display = Rect::from_min_size(rect.min + vec2(14.0, 30.0), vec2(size.x - 28.0, 36.0));
            p.rect(display, CornerRadius::same(3), Color32::from_rgb(6, 6, 6), Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
            p.text(display.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, if digits.is_empty() { "0" } else { digits.as_str() }, FontId::proportional(20.0), Color32::WHITE);
            let keys = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "⌫", "0", "OK"];
            let (w, h) = ((size.x - 28.0 - 16.0) / 3.0, 44.0);
            for (i, key) in keys.iter().enumerate() {
                let (col, row) = ((i % 3) as f32, (i / 3) as f32);
                let button = Rect::from_min_size(pos2(display.left() + col * (w + 8.0), display.bottom() + 10.0 + row * (h + 8.0)), vec2(w, h));
                let response = ui.interact(button, egui::Id::new(("m_keypad", i)), Sense::click());
                let fill = match *key { "OK" => Color32::from_rgb(40, 90, 55), "⌫" => Color32::from_rgb(90, 40, 30), _ => Color32::from_rgb(34, 30, 24) };
                ui.painter().rect(button, CornerRadius::same(4), if response.is_pointer_button_down_on() { Color32::from_rgb(80, 64, 36) } else { fill }, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
                ui.painter().text(button.center(), Align2::CENTER_CENTER, *key, FontId::proportional(17.0), Color32::WHITE);
                if response.clicked() {
                    match *key {
                        "OK" => done = Some(true),
                        "⌫" => {
                            digits.pop();
                        }
                        digit if digits.len() < 5 => digits.push_str(digit),
                        _ => {}
                    }
                }
            }
            let cancel = Rect::from_min_size(pos2(rect.right() - 30.0, rect.top() + 4.0), vec2(26.0, 24.0));
            if ui.interact(cancel, egui::Id::new("m_keypad_x"), Sense::click()).clicked() {
                done = Some(false);
            }
            ui.painter().text(cancel.center(), Align2::CENTER_CENTER, "✕", FontId::proportional(14.0), Color32::from_gray(200));
        });
        match done {
            Some(true) => {
                let value = digits.parse::<i32>().unwrap_or(0).clamp(1, 99_999);
                if kind == 0 {
                    if self.shop_pick == Some(item) {
                        self.shop_amount = value;
                    }
                } else if let Some(entry) = self.buy_cart.iter_mut().find(|c| c.0 == item) {
                    entry.1 = value;
                }
            }
            Some(false) => {}
            None => self.keypad = Some((kind, item, digits)),
        }
    }

    /// "Comprar …? OK / Cancelar" before a shop purchase goes out.
    pub(super) fn buy_confirmation(&mut self, ctx: &egui::Context, screen: Rect) {
        let Some((text, command)) = self.buy_confirm.take() else { return };
        let size = vec2(340.0, 150.0);
        let mut answer: Option<bool> = None;
        egui::Area::new(egui::Id::new("m_buyconfirm")).fixed_pos(screen.center() - size / 2.0).order(egui::Order::Tooltip).show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::click());
            ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::from_rgba_unmultiplied(14, 12, 10, 248));
            gold_outline(ui.painter(), rect);
            let galley = ui.painter().layout(text.clone(), FontId::proportional(14.0), Color32::from_rgb(240, 230, 210), size.x - 30.0);
            ui.painter().galley(pos2(rect.center().x - galley.size().x / 2.0, rect.top() + 18.0), galley, Color32::WHITE);
            let ok = Rect::from_min_size(pos2(rect.left() + 24.0, rect.bottom() - 52.0), vec2(130.0, 38.0));
            let cancel = Rect::from_min_size(pos2(rect.right() - 154.0, rect.bottom() - 52.0), vec2(130.0, 38.0));
            for (button, label, fill, yes) in [(ok, "OK", Color32::from_rgb(40, 90, 55), true), (cancel, "Cancelar", Color32::from_rgb(34, 28, 20), false)] {
                let response = ui.interact(button, egui::Id::new(("m_buyconfirm", yes)), Sense::click());
                ui.painter().rect(button, CornerRadius::same(4), if response.is_pointer_button_down_on() { Color32::from_rgb(80, 64, 36) } else { fill }, Stroke::new(1.0, EDGE), egui::StrokeKind::Inside);
                ui.painter().text(button.center(), Align2::CENTER_CENTER, label, FontId::proportional(14.0), Color32::WHITE);
                if response.clicked() {
                    answer = Some(yes);
                }
            }
        });
        match answer {
            Some(true) => {
                if matches!(command, NetCommand::BuyItems { .. }) {
                    self.buy_cart.clear();
                    self.shop_pick = None;
                }
                self.pending.push(HudOut::Net(command));
            }
            Some(false) => {}
            None => self.buy_confirm = Some((text, command)),
        }
    }
}
