//! `dat_dump <file> <out>`: writes a client data file decrypted.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = std::path::Path::new(&args[1]);
    let bytes = l2_crypto::decrypt_owned(std::fs::read(path).unwrap(), path).unwrap();
    std::fs::write(&args[2], bytes).unwrap();
}
