//! このビルドの識別 (`SAKE_BUILD`): 実行結果に効きうる全てのファイルの SHA-256。ワークスペースの全ての crate のソース
//! (`crates/*/src/`・`crates/*/build/`・`crates/*/build.rs`・`crates/*/Cargo.toml`)、ゲストの C のランタイムのソースと表の元の測った出力 (`guest/` の全て)、
//! ワークスペースの Cargo.toml・Cargo.lock (固定した依存)。記録は自分を録ったビルドを名乗り、別のビルドでの再生を断る。
//! 組み込んだ C のランタイムの DLL のバイト列そのものは、ランタイムの識別 (`sake::trace::runtime`) が別に名乗る (ソースが同じでも道具が違えば DLL は違いうる)。
//!
//! 組み立ての crate に置くので、どこかの一行を直しても、この crate より下は作り直さない。
//!
//! 含めたファイルの一覧は `OUT_DIR/build-files.txt` に書く (試験が、取りこぼしが無いことを確かめる)。
//!
//! ハッシュの形: パスの順 (バイト列の順) に、ワークスペースからの相対パス、0、内容の長さ (u64 の little endian)、内容。

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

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

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let root = manifest.parent().and_then(Path::parent).ok_or("ワークスペースの根が無い")?;
    let mut files = vec![root.join("Cargo.toml"), root.join("Cargo.lock")];
    walk(&root.join("guest"), &mut files)?;
    for entry in fs::read_dir(root.join("crates"))? {
        let dir = entry?.path();
        for name in ["Cargo.toml", "build.rs"] {
            if dir.join(name).is_file() {
                files.push(dir.join(name));
            }
        }
        walk(&dir.join("src"), &mut files)?;
        walk(&dir.join("build"), &mut files)?;
    }
    let mut named = Vec::with_capacity(files.len());
    for path in files {
        named.push((path.strip_prefix(root)?.to_str().ok_or("UTF-8 でないパス")?.replace('\\', "/"), path));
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
    let hex: String = hash.finalize().iter().fold(String::new(), |mut text, byte| { text.push_str(&format!("{byte:02x}")); text });
    println!("cargo:rustc-env=SAKE_BUILD={hex}");
    let listed: String = named.iter().flat_map(|(relative, _)| [relative.as_str(), "\n"]).collect();
    fs::write(PathBuf::from(std::env::var("OUT_DIR")?).join("build-files.txt"), listed)?;
    // ディレクトリの印は、直したファイルも足したファイルも見る。
    for watched in ["crates", "guest", "Cargo.toml", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={}", root.join(watched).display());
    }
    Ok(())
}
