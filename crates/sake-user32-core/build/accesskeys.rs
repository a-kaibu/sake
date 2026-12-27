//! Windows 実機の出力 guest/dxutwin.golden から、キー操作の補助の設定の表を作る。

use sake_tablegen::{hex, table};

/// ゲストが呼ぶ前に置く最後のエラー (これが残れば変えない)。
const MARK: u32 = 1234;

/// 語の並びの Rust の配列の要素 (16 進)。
fn hexes(words: &[u32]) -> Vec<String> {
    words.iter().map(|word| format!("{word:#x}")).collect()
}

/// guest/dxutwin.golden の `sticky`・`toggle`・`filter` の行から、補助の設定の始めの値の表を作る。`sticky` はプロセスで最初の
/// user32 の関数なので最後のエラーを 0 にし、他は変えない。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut out = String::new();
    for (name, constant, doc, count, expected) in [("sticky", "STICKY_KEYS", "STICKYKEYS", 1, 0), ("toggle", "TOGGLE_KEYS", "TOGGLEKEYS", 1, MARK), ("filter", "FILTER_KEYS", "FILTERKEYS", 5, MARK)] {
        let prefix = format!("{name}=0x00000001 error=");
        let line = golden.lines().find_map(|line| line.strip_prefix(prefix.as_str())).ok_or_else(|| format!("{name} の行が無いか TRUE でない"))?;
        let (error, words) = line.split_once(" words=").ok_or_else(|| format!("words の無い行: {line}"))?;
        let words = words.split(',').map(hex).collect::<Result<Vec<u32>, String>>()?;
        let size = words.first().copied().unwrap_or(0);
        if hex(error)? != expected || usize::try_from(size).ok() != Some(usize::saturating_add(count, 1).saturating_mul(4)) {
            return Err(format!("{name} の最後のエラーか構造の大きさが違う: {line}"));
        }
        let values = words.get(1..usize::saturating_add(count, 1)).ok_or_else(|| format!("{name} の語が足りない"))?;
        out.push_str(&table(&format!("始めの {doc} の cbSize の後の語 (guest/dxutwin.golden から build.rs が作る)。"), &format!("const {constant}"), "u32", &hexes(values)));
    }
    out.push_str(&table("プロセスで最初の呼び出しが最後のエラーを 0 にすることを測った操作 (SPI_GETSTICKYKEYS)。", "pub const FIRST", "u32", &["0x3a".to_owned()]));
    Ok(out)
}
