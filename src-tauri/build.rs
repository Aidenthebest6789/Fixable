use std::{env, path::PathBuf, process::Command};

fn main() {
    // Cargo watches the frontend inputs, not node_modules. The helper checks content
    // fingerprints before doing any TypeScript/Vite work, so unchanged runs stay fast.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=manifest.xml");
    println!("cargo:rerun-if-changed=../security/update-public-key.txt");
    assert!(
        env::var_os("CARGO_FEATURE_CUSTOM_PROTOCOL").is_some(),
        "Fixable requires embedded frontend assets. Build with default features."
    );
    for input in [
        "../index.html",
        "../src",
        "../Release note.md",
        "../tsconfig.json",
        "../package.json",
        "../package-lock.json",
        "../scripts/build-frontend.mjs",
        "../dist",
    ] {
        println!("cargo:rerun-if-changed={input}");
    }
    for optional in [
        "../public",
        "../vite.config.ts",
        "../vite.config.js",
        "../vite.config.mts",
        "../vite.config.mjs",
        "../vite.config.cts",
        "../vite.config.cjs",
    ] {
        if std::path::Path::new(optional).exists() {
            println!("cargo:rerun-if-changed={optional}");
        }
    }

    {
        let manifest =
            PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"));
        let root = manifest.parent().expect("Fixable project root");
        let status = Command::new("node")
            .arg(root.join("scripts/build-frontend.mjs"))
            .current_dir(root)
            .status()
            .expect("Node.js is required to build Fixable's frontend. Install Node.js LTS and run npm ci in the project root.");
        assert!(status.success(), "Frontend build failed. See output above. Run npm ci in the Fixable project root if dependencies are missing.");
    }

    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("manifest.xml"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("Tauri build script");
}