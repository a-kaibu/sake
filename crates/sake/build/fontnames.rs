//! 日本語の Windows の機械に有る書体の名前の表を guest/fontnames.932.txt から作る。
//!
//! 行 (日本語の Windows 11 の 808 の PC で取った。1 行に 1 つ):
//! - family=F: .NET の InstalledFontCollection の各々の家族の、英語・日本語・中立の言語の名前。
//! - substitute=S[,C]: 書体の置き換えの表 (HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\FontSubstitutes) の値の名前
//!   (C は文字集合)。縦書きの `@` は落とす。

/// `FONT_NAMES_932` (重なりの無い名前) を作る。知らない行と空の名前はビルドを失敗させる。
pub fn generate(text: &str) -> Result<String, String> {
    let mut names: Vec<&str> = Vec::new();
    for line in text.lines() {
        let name = match line.split_once('=') {
            Some(("family", name)) => name,
            Some(("substitute", name)) => name.split_once(',').map_or(name, |(name, _)| name).trim_start_matches('@'),
            _ => return Err(format!("書体の名前の表に知らない行: {line}")),
        };
        if name.is_empty() {
            return Err("書体の名前の表に空の名前".to_owned());
        }
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let mut out = format!("/// 日本語の Windows の機械に有る書体の名前と置き換えの名前 (guest/fontnames.932.txt)。\nstatic FONT_NAMES_932: [&str; {}] = [\n", names.len());
    for name in names {
        out.push_str(&format!("    {name:?},\n"));
    }
    out.push_str("];\n");
    Ok(out)
}
