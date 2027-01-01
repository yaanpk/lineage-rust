fn main() {
    let args: Vec<String> = std::env::args().collect();
    l2_dat::set_classic_protocol(286);
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    let names = l2_dat::classic::read_game_data_names(&client.read_system_file("L2GameDataName.dat").unwrap()).unwrap();
    let body = client.read_system_file(&args[2]).unwrap();
    let n = |i: u32| names.get(i as usize).cloned().unwrap_or_else(|| format!("#{i}"));
    let mut p = 0usize;
    let u16_ = |p: &mut usize| { let v = u16::from_le_bytes([body[*p], body[*p+1]]); *p += 2; v };
    let u32_ = |p: &mut usize| { let v = u32::from_le_bytes(body[*p..*p+4].try_into().unwrap()); *p += 4; v };
    let count = u32_(&mut p);
    for _ in 0..count.min(400) {
        if p + 40 > body.len() { break }
        let id = u16_(&mut p);
        let (a, b, c) = (u32_(&mut p), u32_(&mut p), u32_(&mut p));
        let (x, y) = (u32_(&mut p) as i32, u32_(&mut p) as i32);
        let s: Vec<i16> = (0..4).map(|_| u16_(&mut p) as i16).collect();
        let d = u32_(&mut p);
        let k = body[p] as usize; p += 1;
        let list: Vec<i32> = (0..k).map(|_| u32_(&mut p) as i32).collect();
        println!("{id} {} | {} | {} | x={x} y={y} {s:?} | {} | {list:?}", n(a), n(b), n(c), n(d));
    }
    println!("fim em {p} de {}", body.len());
}
