use std::fmt::Write;

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-env-changed=VIBEVIEW_VERSION");
    let folder = std::env::var("CARGO_MANIFEST_DIR").expect("folder");
    let mut names: Vec<String> = std::fs::read_dir("assets/icons")
        .expect("icons")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".svg"))
        .collect();
    names.sort();
    let mut list = String::from("pub const ICONS: &[(&str, &[u8])] = &[\n");
    for name in names {
        let path = format!("{folder}/assets/icons/{name}").replace('\\', "/");
        writeln!(list, "    (\"icons/{name}\", include_bytes!(\"{path}\")),").expect("list");
    }
    list.push_str("];\n");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("out"));
    std::fs::write(out.join("icons.rs"), list).expect("icons.rs");
    let version = std::env::var("VIBEVIEW_VERSION").or_else(|_| std::env::var("CARGO_PKG_VERSION")).expect("version");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon_with_id("assets/vibeview.ico", "1")
        .set_icon_with_id("assets/paper.ico", "2")
        .set("ProductName", "VibeView")
        .set("FileDescription", "VibeView")
        .set("FileVersion", &version)
        .set("ProductVersion", &version)
        .compile()
        .expect("resource");
}
