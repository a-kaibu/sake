//! ゲストを作る材料の名前。

use std::path::{Path, PathBuf};

/// clang の -MD が書く `作るもの: 材料 材料 ..` の材料。長い行は `\` で折り、名前の空白には `\` を付ける。
pub(super) fn taken(rule: &str) -> Vec<PathBuf> {
    let whole = rule.replace("\\\r\n", " ").replace("\\\n", " ");
    let Some((_, files)) = whole.split_once(": ") else { return Vec::new() };
    let mut found = Vec::new();
    let mut path = String::new();
    for word in files.split_whitespace() {
        if let Some(front) = word.strip_suffix('\\') {
            path.extend([front, " "]);
        } else {
            path.push_str(word);
            found.push(PathBuf::from(std::mem::take(&mut path)));
        }
    }
    found
}

/// ゲストの .rc が読み込むファイル。`#include "名前"` と、`番号 種類 "名前.拡張子"` の形の資源を使う。
/// 名前は .rc からの相対パス。作り直すかを決めるときも、CI で比べるゲストを選ぶときもここで読む。
pub fn resource_files(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| {
        let (head, rest) = line.trim_start().split_once('"')?;
        let (file, tail) = rest.split_once('"')?;
        let tail = tail.trim();
        if head.starts_with("//") || !(tail.is_empty() || tail.starts_with("//")) {
            return None;
        }
        if let Some(directive) = head.strip_prefix('#') {
            return (directive.trim() == "include").then_some(file);
        }
        (head.split_ascii_whitespace().count() >= 2 && file.contains('.')).then_some(file)
    })
}

/// .rc を取り込む連なりをたどる。循環していても同じものを二度読まない。
pub(super) fn materials(dir: &Path, rc: &Path, scripts: &[PathBuf], read: impl Fn(&Path) -> Result<String, String>) -> Result<Vec<PathBuf>, String> {
    let mut pending = vec![rc.to_owned()];
    let mut left: std::collections::BTreeSet<_> = scripts.iter().collect();
    let mut from = Vec::new();
    while let Some(script) = pending.pop() {
        if !left.remove(&script) {
            continue;
        }
        let text = read(&script)?;
        for file in resource_files(&text) {
            let input = dir.join(file);
            match input.extension().and_then(|extension| extension.to_str()) {
                Some("dll") => continue, // ビルド先の DLL を別に加える。
                Some("rc") => pending.push(input.clone()),
                _ => {}
            }
            from.push(input);
        }
    }
    Ok(from)
}

#[cfg(test)]
mod tests {
    use super::resource_files;

    #[test]
    fn resource_files_include_custom_types_but_not_inline_data() {
        let text = r#"
            # include "shared.rc"
            1 BITMAP "images/red.bmp" // 背景
            ICONS SAKE "images/name with spaces.bin"
            // 2 RCDATA "old.bin"
            CAPTION "one.txt"
            3 RCDATA { "embedded.txt", 0 }
        "#;
        assert_eq!(resource_files(text).collect::<Vec<_>>(), ["shared.rc", "images/red.bmp", "images/name with spaces.bin"]);
    }
}
