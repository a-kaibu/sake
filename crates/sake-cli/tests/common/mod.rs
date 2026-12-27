//! コマンドの試験で共に使うもの。

/// ディレクトリ `dir` の下の `fonts` に機械のフォントを置き、そのパスを返す。
pub fn fonts_in(dir: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let fonts = dir.join("fonts");
    std::fs::create_dir_all(&fonts)?;
    for (name, bytes) in sake_testkit::machine_fonts().map_err(std::io::Error::other)? {
        std::fs::write(fonts.join(name), bytes)?;
    }
    Ok(fonts)
}
