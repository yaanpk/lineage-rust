//! NPC dialogs for the phone HUD, drawn close to the PC client's window: coloured text, inline
//! links, full-width buttons with their icon, centred lines, tables, and the edit boxes and
//! combo boxes whose values `$name` in a bypass stands for.

use egui::{Color32, RichText};
use killer_world::net::NetCommand;
use std::collections::HashMap;

pub const TEXT: Color32 = Color32::from_rgb(220, 214, 200);
pub const LEVEL: Color32 = Color32::from_rgb(255, 204, 51);
pub const LINK: Color32 = Color32::from_rgb(255, 230, 140);

#[derive(Debug, Clone, PartialEq)]
pub enum Span {
    Text { text: String, color: Color32 },
    Link { label: String, action: String, color: Color32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Teleport,
    Quest,
    Normal,
    None,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Line { spans: Vec<Span>, centered: bool },
    Button { label: String, action: String, icon: Icon, color: Color32 },
    /// Rows of cells; a cell holds its own lines, buttons and fields, as the PC lays them out.
    Table(Vec<Vec<Vec<Node>>>),
    Edit { var: String },
    Combo { var: String, options: Vec<String> },
}

#[derive(Default)]
struct Builder {
    nodes: Vec<Node>,
    line: Vec<Span>,
    colors: Vec<Color32>,
    centered: u32,
    table: Option<Vec<Vec<Vec<Node>>>>,
    cell: Option<Cell>,
}

/// A table cell being read: its finished blocks and the line still open.
#[derive(Default)]
struct Cell {
    nodes: Vec<Node>,
    line: Vec<Span>,
}

impl Cell {
    fn finish(mut self) -> Vec<Node> {
        let line = trim_spans(std::mem::take(&mut self.line));
        if !line.is_empty() {
            self.nodes.push(Node::Line { spans: line, centered: false });
        }
        self.nodes
    }
}

impl Builder {
    fn color(&self) -> Color32 {
        self.colors.last().copied().unwrap_or(TEXT)
    }

    fn spans(&mut self) -> &mut Vec<Span> {
        match self.cell.as_mut() {
            Some(cell) => &mut cell.line,
            None => &mut self.line,
        }
    }

    fn text(&mut self, raw: &str) {
        let collapsed = collapse_spaces(&entities(raw));
        if collapsed.is_empty() {
            return;
        }
        let color = self.color();
        let spans = self.spans();
        match spans.last_mut() {
            Some(Span::Text { text, color: c }) if *c == color => text.push_str(&collapsed),
            _ => spans.push(Span::Text { text: collapsed, color }),
        }
    }

    fn link(&mut self, label: String, action: String) {
        let color = if self.colors.is_empty() { LINK } else { self.color() };
        self.spans().push(Span::Link { label, action, color });
    }

    /// Ends the current line (a `<br>`); an empty line still takes its place, like the PC's.
    fn newline(&mut self) {
        if let Some(cell) = self.cell.as_mut() {
            let line = trim_spans(std::mem::take(&mut cell.line));
            if !line.is_empty() {
                cell.nodes.push(Node::Line { spans: line, centered: false });
            }
            return;
        }
        let spans = std::mem::take(&mut self.line);
        let spans = trim_spans(spans);
        self.nodes.push(Node::Line { spans, centered: self.centered > 0 });
    }

    fn flush_line(&mut self) {
        if self.cell.is_none() && !trim_spans(self.line.clone()).is_empty() {
            self.newline();
        } else if self.cell.is_none() {
            self.line.clear();
        }
    }

    fn block(&mut self, node: Node) {
        if self.cell.is_some() {
            self.newline();
            self.cell.as_mut().unwrap().nodes.push(node);
            return;
        }
        self.flush_line();
        self.nodes.push(node);
    }

    /// Closes the open cell into the table's last row.
    fn close_cell(&mut self) {
        if let Some(cell) = self.cell.take()
            && let Some(row) = self.table.as_mut().and_then(|t| t.last_mut())
        {
            row.push(cell.finish());
        }
    }

    fn finish(mut self) -> Vec<Node> {
        if let Some(table) = self.table.take() {
            self.nodes.push(Node::Table(table));
        }
        self.flush_line();
        // No more than one blank line in a row, none at the ends.
        let mut out: Vec<Node> = Vec::new();
        for node in self.nodes {
            let blank = matches!(&node, Node::Line { spans, .. } if spans.is_empty());
            let last_blank = match out.last() {
                None => true,
                Some(Node::Line { spans, .. }) => spans.is_empty(),
                Some(_) => false,
            };
            if blank && last_blank {
                continue;
            }
            out.push(node);
        }
        while matches!(out.last(), Some(Node::Line { spans, .. }) if spans.is_empty()) {
            out.pop();
        }
        out
    }
}

pub fn parse(html: &str, sysstring: &dyn Fn(u32) -> Option<String>) -> Vec<Node> {
    let html = expand_sysstrings(html, sysstring);
    let mut b = Builder::default();
    let mut rest = html.as_str();
    while let Some(start) = rest.find('<') {
        b.text(&rest[..start]);
        if rest[start..].starts_with("<!--") {
            let close = rest[start..].find("-->").map_or(rest.len(), |at| start + at + 3);
            rest = &rest[close..];
            continue;
        }
        let Some(end) = rest[start..].find('>') else { break };
        let tag = &rest[start + 1..start + end];
        let lower = tag.to_ascii_lowercase();
        let closing = lower.starts_with('/');
        let name = lower.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_string();
        rest = &rest[start + end + 1..];
        match (closing, name.as_str()) {
            (false, "br" | "br1") => b.newline(),
            (_, "p") => b.flush_line(),
            (false, "font") => {
                let color = attribute(tag, "color").and_then(|c| color_of(&c)).unwrap_or_else(|| b.color());
                b.colors.push(color);
            }
            (true, "font") => {
                b.colors.pop();
            }
            (false, "center") => {
                b.flush_line();
                b.centered += 1;
            }
            (true, "center") => {
                b.flush_line();
                b.centered = b.centered.saturating_sub(1);
            }
            (false, "table") => {
                b.flush_line();
                if let Some(table) = b.table.take() {
                    b.nodes.push(Node::Table(table));
                }
                b.table = Some(Vec::new());
            }
            (true, "table") => {
                b.close_cell();
                if let Some(table) = b.table.take().filter(|t| t.iter().any(|row| !row.is_empty())) {
                    b.nodes.push(Node::Table(table));
                }
            }
            (false, "tr") => {
                b.close_cell();
                if let Some(table) = b.table.as_mut() {
                    table.push(Vec::new());
                }
            }
            (false, "td") => {
                b.close_cell();
                if b.table.is_some() {
                    if b.table.as_ref().is_some_and(|t| t.is_empty()) {
                        b.table.as_mut().unwrap().push(Vec::new());
                    }
                    b.cell = Some(Cell::default());
                }
            }
            (true, "td") => b.close_cell(),
            (false, "a") => {
                let action = attribute(tag, "action").unwrap_or_default();
                let close = rest.to_ascii_lowercase().find("</a>").unwrap_or(rest.len());
                let label = collapse_spaces(&entities(&strip_tags(&rest[..close])));
                rest = &rest[(close + 4).min(rest.len())..];
                if action.is_empty() {
                    b.text(&label);
                } else {
                    b.link(label.trim().to_string(), action);
                }
            }
            (false, "button") => {
                let action = attribute(tag, "action").unwrap_or_default();
                let self_closing = lower.trim_end().ends_with('/');
                let mut inner_color = None;
                let inner = if self_closing {
                    None
                } else {
                    let lower_rest = rest.to_ascii_lowercase();
                    match (lower_rest.find("</button>"), lower_rest.find("<button")) {
                        (Some(close), next) if next.is_none_or(|n| close < n) => {
                            let raw = &rest[..close];
                            inner_color = raw
                                .to_ascii_lowercase()
                                .find("<font")
                                .and_then(|at| raw[at..].find('>').map(|end| &raw[at + 1..at + end]))
                                .and_then(|font| attribute(font, "color"))
                                .and_then(|c| color_of(&c));
                            let label = strip_tags(raw);
                            rest = &rest[close + "</button>".len()..];
                            Some(label)
                        }
                        _ => None,
                    }
                };
                let label = inner
                    .map(|l| collapse_spaces(&entities(&l)).trim().to_string())
                    .filter(|l| !l.is_empty())
                    .or_else(|| attribute(tag, "value").map(|v| entities(&v)))
                    .unwrap_or_else(|| "OK".into());
                let icon = match attribute(tag, "icon").map(|i| i.to_ascii_uppercase()).as_deref() {
                    Some("TELEPORT") => Icon::Teleport,
                    Some("QUEST") => Icon::Quest,
                    Some(_) => Icon::Normal,
                    None => Icon::None,
                };
                let color = inner_color.unwrap_or(TEXT);
                b.block(Node::Button { label, action, icon, color });
            }
            (false, "edit" | "multiedit") => {
                if let Some(var) = attribute(tag, "var") {
                    b.block(Node::Edit { var });
                }
            }
            (false, "combobox") => {
                if let Some(var) = attribute(tag, "var") {
                    let options = attribute(tag, "list").unwrap_or_default().split(';').map(str::trim).filter(|o| !o.is_empty()).map(String::from).collect();
                    b.block(Node::Combo { var, options });
                }
            }
            _ => {}
        }
    }
    b.text(rest);
    b.finish()
}

fn trim_spans(mut spans: Vec<Span>) -> Vec<Span> {
    if let Some(Span::Text { text, .. }) = spans.first_mut() {
        *text = text.trim_start().to_string();
    }
    if let Some(Span::Text { text, .. }) = spans.last_mut() {
        *text = text.trim_end().to_string();
    }
    spans.retain(|span| !matches!(span, Span::Text { text, .. } if text.is_empty()));
    spans
}

fn collapse_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = true;
        } else {
            if space && !out.is_empty() || space && out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    if space {
        out.push(' ');
    }
    out
}

/// L2 colour names and `RRGGBB`.
pub fn color_of(value: &str) -> Option<Color32> {
    let value = value.trim().trim_start_matches('#');
    match value.to_ascii_uppercase().as_str() {
        "LEVEL" => return Some(LEVEL),
        "FF0000" | "RED" => return Some(Color32::from_rgb(255, 80, 80)),
        _ => {}
    }
    if value.len() == 6 && value.chars().all(|c| c.is_ascii_hexdigit()) {
        let n = u32::from_str_radix(value, 16).ok()?;
        return Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
    }
    None
}

pub fn expand_sysstrings(html: &str, sysstring: &dyn Fn(u32) -> Option<String>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find("&$") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let digits = after.chars().take_while(char::is_ascii_digit).count();
        match (after[digits..].starts_with(';'), after[..digits].parse::<u32>()) {
            (true, Ok(id)) if digits > 0 => {
                out.push_str(&sysstring(id).unwrap_or_default());
                rest = &after[digits + 1..];
            }
            _ => {
                out.push_str("&$");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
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
        let begin = from + found;
        let at = begin + name.len();
        let boundary = begin == 0 || !lower.as_bytes()[begin - 1].is_ascii_alphanumeric();
        let after = lower[at..].trim_start();
        if boundary && let Some(value) = after.strip_prefix('=') {
            let offset = tag.len() - value.len();
            let value = tag[offset..].trim_start();
            return Some(match value.chars().next() {
                Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or("").to_string(),
                _ => value.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("").to_string(),
            });
        }
        from = at;
    }
    None
}

/// `bypass -h X` and `bypass X` go to the server as `X`; `link X` asks for the page `X`. `$name`
/// stands for what the player typed or chose in the field of that name.
pub fn action(action: &str, fields: &HashMap<String, String>) -> Option<NetCommand> {
    let mut action = action.trim().to_string();
    let mut names: Vec<&String> = fields.keys().collect();
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for name in names {
        action = action.replace(&format!("${name}"), fields[name].trim());
    }
    if let Some(rest) = action.strip_prefix("bypass") {
        let rest = rest.trim_start();
        let rest = rest.strip_prefix("-h").map(str::trim_start).unwrap_or(rest);
        // An empty field leaves no trailing space, as on the PC: `admin_move_to $qbox` with the
        // box empty is `admin_move_to`, which opens the GM teleport list.
        let rest = rest.trim_end();
        return (!rest.is_empty()).then(|| NetCommand::Bypass { command: rest.to_string() });
    }
    if let Some(rest) = action.strip_prefix("link") {
        let rest = rest.trim();
        return (!rest.is_empty()).then(|| NetCommand::LinkHtml { link: rest.to_string() });
    }
    None
}

/// What the dialog keeps between frames: the page it parsed and the fields' values.
#[derive(Debug, Default)]
pub struct DialogState {
    source: String,
    nodes: Vec<Node>,
    pub fields: HashMap<String, String>,
}

impl DialogState {
    pub fn nodes(&mut self, html: &str, sysstring: &dyn Fn(u32) -> Option<String>) -> &[Node] {
        if self.source != html {
            self.source = html.to_string();
            self.nodes = parse(html, sysstring);
            self.fields.clear();
            fn collect(nodes: &[Node], fields: &mut HashMap<String, String>) {
                for node in nodes {
                    match node {
                        Node::Edit { var } => {
                            fields.insert(var.clone(), String::new());
                        }
                        Node::Combo { var, options } => {
                            fields.insert(var.clone(), options.first().cloned().unwrap_or_default());
                        }
                        Node::Table(rows) => rows.iter().flatten().for_each(|cell| collect(cell, fields)),
                        _ => {}
                    }
                }
            }
            collect(&self.nodes, &mut self.fields);
        }
        &self.nodes
    }
}

fn spans_ui(ui: &mut egui::Ui, spans: &[Span], size: f32, clicked: &mut Option<String>) {
    for span in spans {
        match span {
            Span::Text { text, color } => {
                ui.label(RichText::new(text).size(size).color(*color));
            }
            Span::Link { label, action, color } => {
                if ui.link(RichText::new(label).size(size).color(*color).underline()).clicked() {
                    *clicked = Some(action.clone());
                }
            }
        }
    }
}

/// Draws the page; returns the action of what was tapped.
pub fn show(ui: &mut egui::Ui, nodes: &[Node], fields: &mut HashMap<String, String>) -> Option<String> {
    let mut clicked = None;
    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
    show_nodes(ui, nodes, fields, &mut clicked, false);
    clicked
}

const SIZE: f32 = 13.0;

/// `in_cell`: inside a table cell, where buttons and fields take the cell's width, side by side
/// with the next cell, as on the PC.
fn show_nodes(ui: &mut egui::Ui, nodes: &[Node], fields: &mut HashMap<String, String>, clicked: &mut Option<String>, in_cell: bool) {
    for node in nodes {
        match node {
            Node::Line { spans, centered } => {
                if spans.is_empty() {
                    ui.add_space(SIZE * 0.6);
                    continue;
                }
                let mut line = |ui: &mut egui::Ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        spans_ui(ui, spans, SIZE, clicked);
                    });
                };
                if *centered {
                    ui.vertical_centered(line);
                } else {
                    line(ui);
                }
            }
            Node::Button { label, action, icon, color } => {
                let mark = match icon {
                    Icon::Teleport => "»  ",
                    Icon::Quest => "?  ",
                    Icon::Normal => "•  ",
                    Icon::None => "",
                };
                let size = if in_cell { SIZE - 1.0 } else { SIZE };
                let text = RichText::new(format!("{mark}{label}")).size(size).color(*color);
                let button = egui::Button::new(text)
                    .fill(Color32::from_rgb(58, 48, 34))
                    .stroke(egui::Stroke::new(1.0, Color32::from_rgb(140, 115, 70)))
                    .corner_radius(4.0)
                    .wrap_mode(egui::TextWrapMode::Truncate)
                    .min_size(egui::vec2(ui.available_width(), if in_cell { 32.0 } else { 30.0 }));
                let response = ui.with_layout(egui::Layout::top_down_justified(egui::Align::Center), |ui| ui.add(button)).inner;
                if response.clicked() {
                    *clicked = Some(action.clone());
                }
            }
            Node::Table(rows) => {
                for row in rows.iter().filter(|row| !row.is_empty()) {
                    let gap = 4.0;
                    let width = ((ui.available_width() - gap * (row.len() as f32 - 1.0)) / row.len() as f32).max(20.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for cell in row {
                            ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                ui.set_width(width);
                                show_nodes(ui, cell, fields, clicked, true);
                            });
                        }
                    });
                }
            }
            Node::Edit { var } => {
                if let Some(value) = fields.get_mut(var) {
                    // A field that looks like one: light box, a hint, tall enough for a finger.
                    egui::Frame::new()
                        .fill(Color32::from_rgb(28, 26, 22))
                        .stroke(egui::Stroke::new(1.0, Color32::from_rgb(170, 140, 80)))
                        .corner_radius(3.0)
                        .inner_margin(egui::Margin::symmetric(4, 6))
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(value)
                                    .frame(egui::Frame::NONE)
                                    .hint_text("toque para digitar")
                                    .text_color(Color32::WHITE)
                                    .desired_width(ui.available_width())
                                    .font(egui::FontId::proportional(SIZE)),
                            );
                        });
                }
            }
            Node::Combo { var, options } => {
                if let Some(value) = fields.get_mut(var) {
                    egui::ComboBox::from_id_salt(var).selected_text(value.clone()).width(ui.available_width()).show_ui(ui, |ui| {
                        for option in options {
                            ui.selectable_value(value, option.clone(), option);
                        }
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_field_leaves_no_trailing_space() {
        let fields = HashMap::from([("qbox".to_string(), String::new())]);
        assert_eq!(action("bypass -h admin_move_to $qbox", &fields), Some(NetCommand::Bypass { command: "admin_move_to".into() }));
    }

    use super::*;

    fn none(_: u32) -> Option<String> {
        None
    }

    #[test]
    fn gatekeeper_page_like_the_pc() {
        let html = r#"<html><body>Gatekeeper Clarissa:<br>
At the mercy of Gods we open the doors. <font color="LEVEL">Would you like</font> to go?<br>
<Button ALIGN=LEFT ICON="TELEPORT" action="bypass -h npc_7_showTeleportList">Teleport</Button>
<Button ALIGN=LEFT ICON="NORMAL" action="bypass -h Link default/BlessingOfProtection.htm"><font color="LEVEL">Ask for a Blessing</font></Button>
<Button ALIGN=LEFT ICON="QUEST" action="bypass Script">Quest</Button>
</body></html>"#;
        let nodes = parse(html, &none);
        assert_eq!(nodes[0], Node::Line { spans: vec![Span::Text { text: "Gatekeeper Clarissa:".into(), color: TEXT }], centered: false });
        let Node::Line { spans, .. } = &nodes[1] else { panic!("{:?}", nodes[1]) };
        assert_eq!(spans[1], Span::Text { text: "Would you like".into(), color: LEVEL });
        assert_eq!(nodes[2], Node::Button { label: "Teleport".into(), action: "bypass -h npc_7_showTeleportList".into(), icon: Icon::Teleport, color: TEXT });
        assert_eq!(nodes[3], Node::Button { label: "Ask for a Blessing".into(), action: "bypass -h Link default/BlessingOfProtection.htm".into(), icon: Icon::Normal, color: LEVEL });
        assert!(matches!(&nodes[4], Node::Button { icon: Icon::Quest, .. }));
        assert_eq!(nodes.len(), 5);
    }

    #[test]
    fn inline_links_tables_fields_and_sysstrings() {
        let html = r#"&$556;<br><center>Shop</center><table><tr><td>Name</td><td><a action="bypass -h buy 1">Buy</a></td></tr></table>
Amount: <edit var="count" width=60><combobox var="kind" list="One;Two">
<a action="bypass -h npc_1_give $count $kind">Give</a> or <a action="link x.htm">back</a>"#;
        let nodes = parse(html, &|id| (id == 556).then(|| "Where to?".into()));
        assert_eq!(nodes[0], Node::Line { spans: vec![Span::Text { text: "Where to?".into(), color: TEXT }], centered: false });
        assert_eq!(nodes[1], Node::Line { spans: vec![Span::Text { text: "Shop".into(), color: TEXT }], centered: true });
        let Node::Table(rows) = &nodes[2] else { panic!("{:?}", nodes[2]) };
        assert_eq!(rows[0][1], vec![Node::Line { spans: vec![Span::Link { label: "Buy".into(), action: "bypass -h buy 1".into(), color: LINK }], centered: false }]);
        assert!(nodes.contains(&Node::Edit { var: "count".into() }));
        assert!(nodes.contains(&Node::Combo { var: "kind".into(), options: vec!["One".into(), "Two".into()] }));
        let mut fields = HashMap::new();
        fields.insert("count".into(), "5".into());
        fields.insert("kind".into(), "Two".into());
        assert_eq!(action("bypass -h npc_1_give $count $kind", &fields), Some(NetCommand::Bypass { command: "npc_1_give 5 Two".into() }));
        assert_eq!(action("link x.htm", &fields), Some(NetCommand::LinkHtml { link: "x.htm".into() }));
    }
}
