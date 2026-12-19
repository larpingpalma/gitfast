use std::env;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

use flate2::Compression;
use flate2::write::ZlibEncoder;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.parent().unwrap();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    // Allow CI to pass an explicit payload binary (e.g. a Linux AppImage or cross-target binary)
    let payload_path = if let Ok(explicit) = env::var("GITFAST_PAYLOAD_PATH") {
        PathBuf::from(explicit)
    } else {
        let bin_name = if cfg!(target_os = "windows") {
            "gitfast.exe"
        } else {
            "gitfast"
        };
        let release_candidate = repo_root.join("target").join("release").join(bin_name);
        if release_candidate.exists() {
            release_candidate
        } else {
            repo_root.join("target").join("debug").join(bin_name)
        }
    };

    println!("cargo:rerun-if-env-changed=GITFAST_PAYLOAD_PATH");
    println!("cargo:rerun-if-changed={}", payload_path.display());
    println!("cargo:rerun-if-changed=setup.rc");
    println!("cargo:rerun-if-changed=../assets/icon.ico");
    println!("cargo:rerun-if-changed=../assets/icon.png");

    let raw_bytes = fs::read(&payload_path).unwrap_or_else(|e| {
        panic!(
            "Failed to read gitfast binary at {} (build `gitfast` first or set GITFAST_PAYLOAD_PATH): {e}",
            payload_path.display()
        )
    });

    let compressed_path = out_dir.join("gitfast.payload.zlib");
    let out_file = File::create(&compressed_path).expect("failed to create compressed payload");
    let mut encoder = ZlibEncoder::new(out_file, Compression::best());
    encoder
        .write_all(&raw_bytes)
        .expect("failed to compress gitfast payload");
    encoder.finish().expect("failed to finish zlib stream");

    #[cfg(target_os = "windows")]
    {
        let _ = embed_resource::compile("setup.rc", embed_resource::NONE);
    }
}
