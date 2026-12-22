//! マニフェスト (Cargo.toml) の表の読み方。

/// マニフェストの `[section]` の中の項目の名前と、`[section.NAME]` の表の名前。
pub(crate) fn entries(manifest: &str, section: &str) -> Vec<(usize, String)> {
    let header = format!("[{section}]");
    let table = format!("[{section}.");
    let mut inside = false;
    let mut out = Vec::new();
    for (at, line) in manifest.lines().enumerate() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == header;
            if let Some(name) = line.strip_prefix(table.as_str()).and_then(|rest| rest.strip_suffix(']')) {
                out.push((at.saturating_add(1), name.trim().trim_matches('"').to_owned()));
            }
            continue;
        }
        if inside && !line.is_empty() && !line.starts_with('#') {
            let name = line.split(['=', '.']).next().unwrap_or("").trim().to_owned();
            out.push((at.saturating_add(1), name));
        }
    }
    out
}
