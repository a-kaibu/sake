//! このビルドの識別 (`SAKE_BUILD`): ワークスペースの全ての crate のソース (`crates/*/src/` 以下と
//! `crates/*/Cargo.toml`) と、ワークスペースの Cargo.toml・Cargo.lock (固定した依存) の SHA-256。
//! 記録は自分を録ったビルドを名乗り、別のビルドでの再生を断る。
//!
//! CP932 の変換の表 (`OUT_DIR/cp932_table.rs`) とコードページの表 (`OUT_DIR/pages_table.rs`) も、Windows 実機の出力 guest/cp932.golden から作る
//! (build/cp932.rs)。golden も識別のハッシュに含める。
//!
//! ハッシュの形: パスの順 (バイト列の順) に、ワークスペースからの相対パス、0、内容の長さ
//! (u64 の little endian)、内容。

#[path = "build/cp932.rs"]
mod cp932;

use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let root = manifest.parent().and_then(Path::parent).ok_or("ワークスペースの根が無い")?;
    let crates = root.join("crates");
    let golden = root.join("guest/cp932.golden");
    let measured = fs::read_to_string(&golden)?;
    let out = PathBuf::from(std::env::var("OUT_DIR")?);
    let table = cp932::generate(&measured).map_err(|error| format!("{}: {error}", golden.display()))?;
    fs::write(out.join("cp932_table.rs"), table)?;
    let pages = cp932::pages(&measured).map_err(|error| format!("{}: {error}", golden.display()))?;
    fs::write(out.join("pages_table.rs"), pages)?;
    let mut files = vec![root.join("Cargo.toml"), root.join("Cargo.lock"), golden.clone(), manifest.join("build/cp932.rs")];
    for entry in fs::read_dir(&crates)? {
        let dir = entry?.path();
        if !dir.is_dir() {
            continue;
        }
        files.push(dir.join("Cargo.toml"));
        walk(&dir.join("src"), &mut files)?;
    }
    let mut named = Vec::with_capacity(files.len());
    for path in files {
        let relative = path.strip_prefix(root)?.to_str().ok_or("UTF-8 でないパス")?.replace('\\', "/");
        named.push((relative, path));
    }
    named.sort();
    let mut hash = Sha256::new();
    for (relative, path) in &named {
        let bytes = fs::read(path)?;
        hash.update(relative.as_bytes());
        hash.update([0]);
        hash.update(u64::try_from(bytes.len())?.to_le_bytes());
        hash.update(&bytes);
    }
    let hex: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    println!("cargo:rustc-env=SAKE_BUILD={hex}");
    println!("cargo:rerun-if-changed={}", crates.display());
    println!("cargo:rerun-if-changed={}", root.join("Cargo.toml").display());
    println!("cargo:rerun-if-changed={}", root.join("Cargo.lock").display());
    println!("cargo:rerun-if-changed={}", golden.display());
    println!("cargo:rerun-if-changed={}", manifest.join("build").display());
    Ok(())
}

/// `dir` 以下の全てのファイル (無ければ何もしない)。
fn walk(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() { walk(&path, files)? } else { files.push(path) }
    }
    Ok(())
}
