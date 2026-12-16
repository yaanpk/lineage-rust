//! Loads the client's data tables and reports the first failure: `tables_probe <client>`.
struct Print;
impl log::Log for Print {
    fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Warn }
    fn log(&self, r: &log::Record) { if self.enabled(r.metadata()) { println!("{}: {}", r.level(), r.args()); } }
    fn flush(&self) {}
}

fn main() {
    let _ = log::set_logger(&Print);
    log::set_max_level(log::LevelFilter::Warn);
    let root = std::env::args().nth(1).expect("pasta do cliente");
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&root)).expect("cliente");
    println!("crônica: {:?} classic: {:?}", client.chronicle(), l2_dat::classic_protocol());
    match client.tables() {
        Ok(t) => println!("ok: {} npcs, {} chargrp, {} armas, {} armaduras, {} nomes de itens", t.npcgrp.len(), t.chargrp_high_five.len(), t.weapongrp.len(), t.armorgrp.len(), t.itemname.len()),
        Err(e) => println!("falhou: {e}"),
    }
}
