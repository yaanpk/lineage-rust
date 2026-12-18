//! `class_probe <client> <Package.Class>...`: CollisionRadius/Height from class defaults.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut client = killer_assets::client::Client::open(std::path::Path::new(&args[1])).expect("cliente");
    for class in &args[2..] {
        println!("{class}: {:?}", client.class_float_defaults(class, &["CollisionRadius", "CollisionHeight", "DrawScale"]));
    }
}
