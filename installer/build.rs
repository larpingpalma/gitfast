use std::env;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

use flate2::Compression;
use flate2::write::ZlibEncoder;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.parent().unwrap();
    let exe_path = repo_root.join("target").join("release").join("gitfast.exe");
    let icon_path = repo_root.join("assets").join("icon.ico");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    println!("cargo:rerun-if-changed={}", exe_path.display());
    println!("cargo:rerun-if-changed={}", icon_path.display());
    println!("cargo:rerun-if-changed=setup.rc");

    let raw_exe = fs::read(&exe_path).unwrap_or_else(|e| {
        panic!(
            "Failed to read release binary at {} (run `cargo build --release` in gitfast/ first): {e}",
            exe_path.display()
        )
    });

    let compressed_path = out_dir.join("gitfast.exe.zlib");
    let out_file = File::create(&compressed_path).expect("failed to create compressed payload");
    let mut encoder = ZlibEncoder::new(out_file, Compression::best());
    encoder
        .write_all(&raw_exe)
        .expect("failed to compress gitfast.exe");
    encoder.finish().expect("failed to finish zlib stream");

    #[cfg(target_os = "windows")]
    {
        let _ = embed_resource::compile("setup.rc", embed_resource::NONE);
    }
}
