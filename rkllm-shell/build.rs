fn main() {
    // Copy hollama static files to the output directory so they can be served at runtime
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let static_dir = std::path::Path::new(&manifest_dir).join("src/static/hollama");
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let out_static = std::path::Path::new(&out_dir).join("static/hollama");

    if static_dir.exists() {
        // Remove existing output dir if it exists
        if out_static.exists() {
            std::fs::remove_dir_all(&out_static).ok();
        }
        // Copy the static directory
        if let Err(e) = copy_dir_recursive(&static_dir, &out_static) {
            eprintln!("Failed to copy static files: {}", e);
            std::process::exit(1);
        }
        println!("cargo:rerun-if-changed={}", static_dir.display());
    } else {
        println!("cargo:warning=Static directory not found: {}", static_dir.display());
    }
}

fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}
