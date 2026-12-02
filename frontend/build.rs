use std::env;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root_dir = manifest_dir.parent().unwrap();

    // Embed Windows application icon & version info
    let rc_path = root_dir.join("resources").join("ghostframe.rc");
    if rc_path.exists() {
        embed_resource::compile(&rc_path, embed_resource::NONE);
    }
    println!("cargo:rerun-if-changed={}", rc_path.display());
}
