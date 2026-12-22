fn main() {
    #[cfg(feature = "editor")]
    build_editor();
}

#[cfg(feature = "editor")]
fn build_editor() {
    use std::{env, fs, path::PathBuf, process::Command};

    const SOURCE: &str = "plugins/admin/editor";
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-changed=src/inline.rs");
    println!("cargo:rerun-if-changed=src/content/block.rs");
    println!("cargo:rerun-if-changed=src/seo/templates.rs");
    println!("cargo:rerun-if-changed=plugins/admin/checks.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = "wasm32-unknown-unknown";
    let success = Command::new(env::var_os("CARGO").unwrap())
        .current_dir(SOURCE)
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .args([
            "build",
            "--locked",
            "--release",
            "--target",
            target,
            "--target-dir",
        ])
        .arg(&out)
        .status()
        .expect("compile Rustle editor");
    assert!(
        success.success(),
        "Install the editor target with rustup target add wasm32-unknown-unknown"
    );

    let wasm = out.join(target).join("release/rustle_editor.wasm");
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(wasm)
        .web(true)
        .unwrap()
        .omit_default_module_path(false)
        .typescript(false)
        .generate(&out)
        .expect("generate editor bindings");

    // Start the generated module directly. All event handlers live in Rust.
    let path = out.join("rustle_editor.js");
    let bindings = fs::read_to_string(&path).unwrap();
    fs::write(path, bindings + "\nawait __wbg_init();\n").unwrap();
}
