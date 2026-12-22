//! Windows 実機で測ったコードページごとの先頭のバイト (guest/charpages.golden) から、sake の表
//! (`OUT_DIR/charpages_table.rs`) を作る。表の形は crates/sake/src/win/user32/charstep.rs と同じ。
//!
//! guest/charpages.golden の行 (書き方は guest/charpages.c):
//! - `始め>終わり:進む数,進む数,エラー`: コードページの範囲。エラーが 04d2 (変えない) なら使えるコードページ。
//! - `lead.<コードページ>=始め>終わり ...`: 先頭のバイトの範囲。

use crate::emit::table;

/// 最後のエラーを変えなかった印 (guest/charpages.c の MARK)。
const UNCHANGED: &str = "04d2";
/// 既定の名前のコードページ (CP_ACP・CP_OEMCP・CP_MACCP・CP_THREAD_ACP) の終わり。設定で決まるので表に入れない。
const LAST_ALIAS: u16 = 3;

/// `始め>終わり` の範囲。
fn span(text: &str) -> Result<(u16, u16), String> {
    let (start, end) = text.split_once('>').ok_or_else(|| format!("> の無い範囲: {text}"))?;
    let unit = |text: &str| u16::from_str_radix(text, 16).map_err(|error| format!("{text}: {error}"));
    Ok((unit(start)?, unit(end)?))
}

/// guest/charpages.golden から `VALID_PAGES` (使えるコードページの範囲) と `PAGE_LEADS` (先頭のバイトの範囲) を作る。
///
/// # 契約
/// - 拒む: 隙間か重なりのある範囲、書き方の違う行なら `Err`
/// - 後: 二つの表の Rust のソース
pub fn generate(golden: &str) -> Result<String, String> {
    let mut valid = Vec::new();
    let mut leads = Vec::new();
    let mut next = 0u32;
    for line in golden.lines() {
        if let Some(rest) = line.strip_prefix("lead.") {
            let (page, ranges) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
            let page = u16::from_str_radix(page, 16).map_err(|error| format!("{line}: {error}"))?;
            let ranges = ranges.split_whitespace().map(span).collect::<Result<Vec<_>, _>>()?;
            leads.push(format!("({page:#06x}, &{ranges:?})"));
            continue;
        }
        let (pages, answer) = line.split_once(':').ok_or_else(|| format!("表の形に収まらない行: {line}"))?;
        let (start, end) = span(pages)?;
        if u32::from(start) != next || end < start {
            return Err(format!("範囲に隙間か重なりがある: {line}"));
        }
        next = u32::from(end).saturating_add(1);
        if answer.ends_with(UNCHANGED) && start > LAST_ALIAS {
            valid.push(format!("({start:#06x}, {end:#06x})"));
        }
    }
    if next != 0x1_0000 {
        return Err("範囲が FFFF で終わらない".to_owned());
    }
    let mut out = table("使えるコードページの範囲 (始め, 終わり)。既定の名前 0 から 3 は入れない。", "static VALID_PAGES", "(u16, u16)", &valid);
    out.push_str(&table("先頭のバイトのあるコードページと、その範囲 (始め, 終わり)。", "static PAGE_LEADS", "(u16, &[(u8, u8)])", &leads));
    Ok(out)
}
