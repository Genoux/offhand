use std::{env, fs};

fn main() {
    let root = env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory");
    let channel = fs::read_to_string(std::path::Path::new(&root).join("../../packaging/channel"))
        .expect("packaging/channel");
    if channel.trim() == "experimental" {
        println!("cargo:rustc-env=OFFHAND_EXPERIMENTAL_BUILD=1");
        println!("cargo:rustc-env=OFFHAND_VERSION=8.2-experimental");
    }
    println!("cargo:rerun-if-changed=../../packaging/channel");
}
