//! 凍結した Pin の規則 (docs/lint-pins.txt) が実装の行を切り出すための道具。新しい規則からは使わない
//! (pins-frozen が、挙げたファイルの他で使うことを拒む)。

/// 関数 `name` の本体 (次の `\n}\n` まで)。
pub(crate) fn body<'a>(text: &'a str, name: &str) -> &'a str {
    text.split(&format!("fn {name}(")).nth(1).and_then(|rest| rest.find("\n}").map(|end| &rest[..end])).unwrap_or("")
}
