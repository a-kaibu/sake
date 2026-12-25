//! Windows 実機で測った文字の種類の表 (guest/dxfont.golden、書き方は guest/dxfont.c) から、usp10 の表 (`OUT_DIR/scripts_table.rs`) を作る。
//!
//! 読むのは `scripts.count=N` の行と、その後の N 個の ` W0,W1` (SCRIPT_PROPERTIES の二語) の行 (語は全て 16 進)。

use sake_tablegen::{hex, table};

/// guest/dxfont.golden から文字の種類の表 `SCRIPTS`。
pub fn generate(golden: &str) -> Result<String, String> {
    let mut lines = golden.lines().skip_while(|line| !line.starts_with("scripts.count="));
    let count = hex(lines.next().and_then(|line| line.strip_prefix("scripts.count=")).ok_or("scripts.count の行が無い")?)?;
    let mut items = Vec::new();
    for _ in 0..count {
        let line = lines.next().unwrap_or("");
        let (first, second) = line.strip_prefix(' ').and_then(|rest| rest.split_once(',')).ok_or_else(|| format!("二語でない行: {line}"))?;
        items.push(format!("[{:#x}, {:#x}]", hex(first)?, hex(second)?));
    }
    let mut out = format!("/// 文字の種類の数。\npub(super) const SCRIPT_COUNT: u32 = {count};\n");
    out.push_str(&table("文字の種類ごとの SCRIPT_PROPERTIES の二語。", "pub(super) static SCRIPTS", "[u32; 2]", &items));
    Ok(out)
}
