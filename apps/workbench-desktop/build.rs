use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=workbench/tauri.conf.json");
    println!("cargo:rerun-if-changed=../../target-windows/workbench-ui");
    println!("cargo:rerun-if-changed=../../schemas/workbench/commands.json");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    // Original source-generated icon, not a downloaded or unlicensed asset.
    let icons = root.join("icons");
    fs::create_dir_all(&icons).expect("create icon directory");
    let mut rgba = Vec::with_capacity(32 * 32 * 4);
    for y in 0..32 {
        for x in 0..32 {
            let letter = (8..24).contains(&y)
                && ((8..12).contains(&x)
                    || (20..24).contains(&x)
                    || ((10..20).contains(&x) && (8..12).contains(&y)));
            rgba.extend_from_slice(if letter {
                &[63, 220, 175, 255]
            } else {
                &[24, 32, 48, 255]
            });
        }
    }
    let output = fs::File::create(icons.join("icon.png")).expect("create icon");
    let mut encoder = png::Encoder::new(output, 32, 32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("encode icon header")
        .write_image_data(&rgba)
        .expect("encode icon pixels");
    // ICO supports an embedded PNG payload. Reuse the same original pixels,
    // with a single 32x32/32-bit entry; no external icon tool or artwork.
    let png = fs::read(icons.join("icon.png")).expect("read encoded icon");
    let mut ico = vec![0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0];
    ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&png);
    fs::write(icons.join("icon.ico"), ico).expect("write Windows icon");
    // 命令单一真源：manifest 只从 schemas/workbench/commands.json 派生，build.rs 不再维护第二份清单。
    // tauri-build 的 AppManifest::commands 要求 &'static [&'static str]；构建脚本进程生命周期即编译生命周期，
    // 这里按编译期常量泄漏，避免在构建脚本里再抄一份命令名。
    let catalog_path = root.join("../../schemas/workbench/commands.json");
    let catalog: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(&catalog_path).expect("read workbench command catalog"),
    )
    .expect("parse workbench command catalog");
    assert_eq!(
        catalog["schema_version"], 1,
        "unsupported command catalog schema"
    );
    let mut commands: Vec<&'static str> = Vec::new();
    for item in catalog["commands"]
        .as_array()
        .expect("workbench command catalog commands array")
    {
        let name = item["name"]
            .as_str()
            .expect("workbench command name")
            .to_owned();
        assert!(!name.is_empty(), "workbench command name must not be empty");
        assert!(
            !commands.contains(&name.as_str()),
            "duplicate workbench command in catalog: {name}"
        );
        let leaked: &'static str = String::leak(name);
        commands.push(leaked);
    }
    assert!(
        !commands.is_empty(),
        "workbench command catalog must not be empty"
    );
    let manifest_commands: &'static [&'static str] = Box::leak(commands.into_boxed_slice());
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .config_path("workbench/tauri.conf.json")
            .app_manifest(tauri_build::AppManifest::new().commands(manifest_commands)),
    )
    .expect("build bootstrap ACL and assets");
}
