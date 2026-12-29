use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dist = manifest_dir.join("../../../frontend/dist");
    let staged = manifest_dir.join("spa-assets");

    println!("cargo:rerun-if-changed={}", dist.display());
    println!("cargo:rerun-if-changed=build.rs");

    if staged.exists() {
        fs::remove_dir_all(&staged).expect("clear previous SPA staging directory");
    }
    fs::create_dir_all(&staged).expect("create SPA staging directory");

    if dist.join("index.html").is_file() {
        copy_dir(&dist, &staged).expect("copy frontend/dist into SPA staging directory");
        println!("cargo:rustc-cfg=billbridge_spa_embedded");
    } else {
        fs::write(staged.join("index.html"), fallback_index_html())
            .expect("write fallback SPA index.html");
    }

    println!("cargo:rustc-check-cfg=cfg(billbridge_spa_embedded)");
}

fn fallback_index_html() -> &'static str {
    r#"<!doctype html>
<html lang="zh-CN">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>BillBridge</title>
  </head>
  <body>
    <h1>BillBridge</h1>
    <p>Frontend assets are not embedded. Build frontend/dist, then rebuild bill-server.</p>
    <div id="root"></div>
  </body>
</html>
"#
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dest = to.join(entry.file_name());
        if src.is_dir() {
            copy_dir(&src, &dest)?;
        } else {
            fs::copy(&src, &dest)?;
        }
    }
    Ok(())
}
