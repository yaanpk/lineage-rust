fn main() {
    let a: Vec<String> = std::env::args().collect();
    let names = l2_dat::classic::read_game_data_names(&std::fs::read(&a[1]).unwrap()).unwrap();
    let rows = l2_dat::classic::read_actionname(&std::fs::read(&a[2]).unwrap(), &names).unwrap();
    println!("{} ações", rows.len());
    for r in rows.iter().filter(|r| r.id < 20 || r.id == 5000) {
        println!("{} {} {:?} {:?} {:?}", r.id, r.category, r.name, r.icon, r.cmd);
    }
}
