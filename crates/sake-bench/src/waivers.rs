//! 理由つきで認めた増加 (`docs/perf-waivers/*.tsv`)。
//!
//! 一行は `シナリオ<TAB>数の名前<TAB>認める増え幅<TAB>理由`。CI は比べる範囲 (変更前から今まで) で足されたファイルだけを渡す。
//! 同じ数の行は足し合わせる。書いた幅を超えた増加と、行の無い増加は落ちる。

use crate::table::Table;

/// ファイル `file` の中身 `text` の行を `allowed` に足す。
///
/// # 契約
/// - 拒む: 四つの欄でない行、整数でない幅、空の理由 @test(a_waiver_needs_a_width_and_a_reason)
/// - 後: `#` で始まる行と空行を除いた全ての行の幅を、シナリオと数ごとに足す @test(a_waiver_needs_a_width_and_a_reason)
/// - 失敗: 変えうる allowed — 拒んだ行の前の行は足してある
pub fn read(file: &str, text: &str, allowed: &mut Table) -> Result<(), String> {
    for (at, line) in text.lines().enumerate() {
        let number = at.saturating_add(1);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let (Some(scenario), Some(name), Some(width), Some(reason), None) = (fields.next(), fields.next(), fields.next(), fields.next(), fields.next()) else {
            return Err(format!("{file} の {number} 行目: シナリオ・数・増え幅・理由の四つの欄でない"));
        };
        if reason.trim().is_empty() {
            return Err(format!("{file} の {number} 行目: 理由が無い"));
        }
        let width = width.parse::<u64>().map_err(|error| format!("{file} の {number} 行目: 増え幅 {width}: {error}"))?;
        let total = allowed.entry((scenario.to_owned(), name.to_owned())).or_default();
        *total = total.saturating_add(width);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{INSTRUCTIONS, Increase, compare};

    fn table(rows: &[(&str, u64)]) -> Table {
        rows.iter().map(|&(name, value)| (("s".to_owned(), name.to_owned()), value)).collect()
    }

    #[test]
    fn a_waiver_needs_a_width_and_a_reason() {
        let mut allowed = Table::new();
        read("w", "# 見出し\ns\tallocs\t2\t理由\n\ns\tallocs\t3\t別の理由\n", &mut allowed).unwrap();
        assert_eq!(allowed, table(&[("allocs", 5)]));
        for bad in ["s\tallocs\t2", "s\tallocs\t2\t ", "s\tallocs\t-1\t理由", "s\tallocs\t2\t理由\t余り"] {
            assert!(read("w", bad, &mut Table::new()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_waiver_covers_only_its_own_width() {
        let before = table(&[("allocs", 10), ("steps", 10), (INSTRUCTIONS, 1000)]);
        let waived = table(&[("allocs", 2), (INSTRUCTIONS, 100)]);
        let within = compare(&before, &table(&[("allocs", 12), ("steps", 10), (INSTRUCTIONS, 1150)]), &waived, None, Increase::Refused);
        assert!(within.failures.is_empty(), "{within:?}");
        assert_eq!(within.notes.len(), 2);
        let over = compare(&before, &table(&[("allocs", 13), ("steps", 11), (INSTRUCTIONS, 1151)]), &waived, None, Increase::Refused);
        assert_eq!(over.failures.len(), 3, "{over:?}");
    }
}
