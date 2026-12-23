//! 関数の切り出し (ほかの規則が使う)。

/// 関数と、その行の数と始まりの行。
pub fn functions(text: &str) -> Vec<(String, usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(line) = lines.get(at) {
        let indent = line.len().saturating_sub(line.trim_start().len());
        let trimmed = line.trim_start();
        let declaration = ["pub(super) fn ", "pub(crate) fn ", "pub const fn ", "pub fn ", "const fn ", "fn "]
            .iter()
            .find_map(|prefix| trimmed.strip_prefix(prefix));
        if let Some(rest) = declaration
            && !trimmed.trim_end().ends_with(';')
        {
            let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            // 本体が同じ行で閉じる関数 (`fn f() {}`) は一行。次の同じ字下げの `}` まで数えると、後ろの
            // 関数まで一つに数えてしまう。
            if trimmed.trim_end().ends_with("{}") {
                out.push((name, 1, at.saturating_add(1)));
                at = at.saturating_add(1);
                continue;
            }
            let close = format!("{}}}", " ".repeat(indent));
            let end = lines.iter().enumerate().skip(at.saturating_add(1)).find(|(_, l)| l.starts_with(&close) && l.trim() == "}").map(|(i, _)| i);
            if let Some(end) = end {
                out.push((name, end.saturating_sub(at).saturating_add(1), at.saturating_add(1)));
                at = end;
            }
        }
        at = at.saturating_add(1);
    }
    out
}
