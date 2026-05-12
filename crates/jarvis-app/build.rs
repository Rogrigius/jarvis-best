fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let lib_path = std::path::Path::new(&manifest_dir)
        .join("..\\..\\lib\\windows\\amd64");

    println!("cargo:rustc-link-search=native={}", lib_path.display());

    #[cfg(windows)]
    embed_manifest(&manifest_dir);
}

#[cfg(windows)]
fn embed_manifest(manifest_dir: &str) {
    use std::path::Path;

    let manifest_path = Path::new(manifest_dir).join("windows.manifest");
    if !manifest_path.is_file() {
        println!(
            "cargo:warning=windows.manifest missing at {}",
            manifest_path.display()
        );
        return;
    }
    let mut res = winres::WindowsResource::new();
    res.set_manifest_file(manifest_path.to_str().expect("utf8 path"));
    if let Err(e) = res.compile() {
        println!("cargo:warning=winres (manifest): {}", e);
    }
}
