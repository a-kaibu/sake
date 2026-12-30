//! 実機の記録 (guest/<名前>.golden) と、CI の Windows の記録の違い (guest/windows-2025/<名前>.diff) との照合。
//!
//! 違いは文脈の行の無い統一形式の差分。golden に当てて CI の Windows の記録に戻し、全ての行を比べる。

/// 記録との照合の仕方。
#[derive(Clone, Copy, Debug)]
pub struct Measured<'a> {
    /// 差分。
    pub changes: &'a str,
    /// golden のままでもよい。
    pub two_ways: bool,
    /// 初めと終わりが合う行の、終わりの置き換え (guest/guests.toml の same)。
    pub same: &'a [[String; 3]],
}

/// 実機が書いた行。ゲストはコードページのバイトをそのまま書くので、文字にせずに比べる。改行は CRLF だけ。
fn rows(bytes: &[u8]) -> Option<Vec<&[u8]>> {
    let mut rows: Vec<&[u8]> = bytes.split(|&byte| byte == b'\n').collect();
    if rows.pop() != Some(b"") {
        return None;
    }
    rows.into_iter().map(|row| row.strip_suffix(b"\r")).collect()
}

/// 差分の区切り `@@ -始まり,行数 +..` の、golden で写し終える行の数。行を足すだけなら、始まりは足す所の前の行。
fn copied(hunk: &str) -> Option<usize> {
    let old = hunk.strip_prefix("@@ -")?.split(' ').next()?;
    let (start, count) = old.split_once(',').unwrap_or((old, "1"));
    let start: usize = start.parse().ok()?;
    if count == "0" { Some(start) } else { start.checked_sub(1) }
}

/// `golden` に `changes` を当てた行。差分が golden のものでなければ `None`。
fn applied<'a>(golden: &[&'a [u8]], changes: &'a str) -> Option<Vec<&'a [u8]>> {
    let mut left = golden.iter().copied();
    let (mut found, mut at) = (Vec::new(), 0_usize);
    for line in changes.lines().skip(2) {
        if let Some(row) = line.strip_prefix('+') {
            found.push(row.as_bytes());
        } else if let Some(row) = line.strip_prefix('-') {
            (left.next()? == row.as_bytes()).then_some(())?;
            at = at.checked_add(1)?;
        } else {
            let until = copied(line)?;
            for _ in at..until {
                found.push(left.next()?);
            }
            at = until;
        }
    }
    found.extend(left);
    Some(found)
}

/// CI の Windows の記録: `golden` に `changes` を当てたもの。
///
/// # Errors
///
/// 差分が golden のものでない。
pub fn measured_there(golden: &[u8], changes: &str) -> Result<Vec<u8>, String> {
    let golden = rows(golden).ok_or("記録の改行が CRLF でない")?;
    let applied = applied(&golden, changes).ok_or("差分が記録に当たらない")?;
    Ok(applied.into_iter().flat_map(|row| [row, b"\r\n"].concat()).collect())
}

/// `row` の終わりを、`same` の初めて合うもので置き換えた行。
fn replaced(row: &[u8], same: &[[String; 3]]) -> Vec<u8> {
    let front = |[start, end, _]: &&[String; 3]| row.strip_suffix(end.as_bytes()).is_some_and(|front| front.starts_with(start.as_bytes()));
    same.iter().find(front).and_then(|[_, end, to]| Some([row.strip_suffix(end.as_bytes())?, to.as_bytes()].concat())).unwrap_or_else(|| row.to_vec())
}

/// `got` が記録に合うか。`measured` があれば、CI の Windows の記録と比べる。
///
/// # Errors
///
/// 差分が golden のものでない。
pub fn matches(golden: &[u8], measured: Option<Measured<'_>>, got: &[u8]) -> Result<bool, String> {
    let Some(measured) = measured else { return Ok(golden == got) };
    if measured.two_ways && golden == got {
        return Ok(true);
    }
    let expected = measured_there(golden, measured.changes)?;
    Ok(rows(got).is_some_and(|got| got.iter().flat_map(|row| [replaced(row, measured.same).as_slice(), b"\r\n"].concat()).eq(expected)))
}

/// 二つの並びの初めと終わりの、同じ物の数。
#[must_use]
pub fn unchanged<T: PartialEq>(old: &[T], new: &[T]) -> (usize, usize) {
    let front = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let back = old.iter().skip(front).rev().zip(new.iter().skip(front).rev()).take_while(|(a, b)| a == b).count();
    (front, back)
}

/// 二つの出力の違う所: 初めと終わりの同じ行を除いた残り。
#[must_use]
pub fn difference(golden: &[u8], got: &[u8]) -> String {
    let split = |bytes: &'_ [u8]| -> Vec<String> { String::from_utf8_lossy(bytes).lines().map(str::to_owned).collect() };
    let (golden, got) = (split(golden), split(got));
    let (front, back) = unchanged(&golden, &got);
    let middle = |sign: char, rows: &[String]| -> String {
        let until = rows.len().saturating_sub(back);
        rows.iter().enumerate().take(until).skip(front).flat_map(|(at, row)| [format!("{sign}{}: {row}", at.saturating_add(1)), "\n".to_owned()]).collect()
    };
    [middle('-', &golden), middle('+', &got)].concat()
}

/// 照合する二つのバイト列で最初に違う場所。末尾を越えた側は None。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteDifference {
    /// 0 から数えた場所。
    pub offset: usize,
    /// 記録のバイト。
    pub expected: Option<u8>,
    /// 出力のバイト。
    pub observed: Option<u8>,
}

/// 比較が失敗したときだけ作る報告。照合の答えには使わない。
pub struct Diagnostic {
    /// 取得したままの出力が元の golden と一致したか。
    pub original_exact: bool,
    /// 取得したままの出力のバイト数。
    pub raw_bytes: usize,
    /// この機械で照合する記録のバイト数。
    pub expected_bytes: usize,
    /// 照合する出力 (same の置き換え後) のバイト数。
    pub compared_bytes: usize,
    /// 照合するバイト列で最初に違う所。
    pub first: Option<ByteDifference>,
    /// 照合する記録と出力の行の差。
    pub lines: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "original_exact={} raw_bytes={} expected_bytes={} compared_bytes={}", self.original_exact, self.raw_bytes, self.expected_bytes, self.compared_bytes)?;
        if self.lines.is_empty() && let Some(first) = self.first {
            writeln!(f, "最初に違うバイト (0 から): offset={} expected={:02x?} observed={:02x?}", first.offset, first.expected, first.observed)?;
        }
        f.write_str(&self.lines)
    }
}

/// 照合した記録と出力の差。改行や文字にできないバイトだけが違う場合も、差が空に見えない。
///
/// # Errors
/// 差分が golden のものでない。
pub fn diagnostic(golden: &[u8], measured: Option<Measured<'_>>, got: &[u8]) -> Result<Diagnostic, String> {
    let (expected, compared) = match measured {
        None => (golden.to_vec(), got.to_vec()),
        Some(measured) => {
            let expected = measured_there(golden, measured.changes)?;
            let compared = rows(got).map_or_else(|| got.to_vec(), |got| got.iter().flat_map(|row| [replaced(row, measured.same).as_slice(), b"\r\n"].concat()).collect());
            (expected, compared)
        }
    };
    let first = if expected == compared {
        None
    } else {
        let offset = expected.iter().zip(&compared).take_while(|(a, b)| a == b).count();
        Some(ByteDifference { offset, expected: expected.get(offset).copied(), observed: compared.get(offset).copied() })
    };
    Ok(Diagnostic { original_exact: golden == got, raw_bytes: got.len(), expected_bytes: expected.len(), compared_bytes: compared.len(), first, lines: difference(&expected, &compared) })
}

#[cfg(test)]
mod tests {
    use super::{ByteDifference, Measured, diagnostic, difference, matches, measured_there};

    const GOLDEN: &[u8] = b"one=1\r\ntwo=2\r\nthree=3\r\nfour=4\r\n";
    const CHANGES: &str = "--- a\n+++ b\n@@ -2 +2 @@\n-two=2\n+two=7\n@@ -3,0 +4,2 @@\n+more=8\n+more=9\n";
    const NATIVE: &[u8] = b"one=1\r\ntwo=7\r\nthree=3\r\nmore=8\r\nmore=9\r\nfour=4\r\n";

    #[test]
    fn a_value_a_place_or_a_count_that_differs_is_refused() {
        let measured = Measured { changes: CHANGES, two_ways: false, same: &[] };
        assert_eq!(measured_there(GOLDEN, CHANGES), Ok(NATIVE.to_vec()));
        assert_eq!(matches(GOLDEN, Some(measured), NATIVE), Ok(true));
        let text = String::from_utf8(NATIVE.to_vec()).unwrap();
        for bad in [text.replace("two=7", "two=8"), text.replace("more=8\r\nmore=9", "more=9\r\nmore=8"), text.replace("more=9\r\n", ""), format!("{text}extra\r\n"), text.replace("\r\n", "\n"), text.trim_end().to_owned()] {
            assert_eq!(matches(GOLDEN, Some(measured), bad.as_bytes()), Ok(false), "{bad}");
        }
        assert!(matches(NATIVE, Some(measured), NATIVE).is_err());
        assert_eq!(matches(GOLDEN, None, GOLDEN), Ok(true));
        assert_eq!(matches(GOLDEN, None, NATIVE), Ok(false));
    }

    #[test]
    fn dlglist_accepts_only_the_two_complete_windows_records() {
        const OLD: &[u8] = include_bytes!("../../../guest/dlglist.golden");
        const DIFFERENCE: &str = include_str!("../../../guest/windows-2025/dlglist.diff");
        let observed = measured_there(OLD, DIFFERENCE).unwrap();
        let measured = Measured { changes: DIFFERENCE, two_ways: true, same: &[] };
        assert_eq!(OLD.len(), observed.len());
        assert_eq!(matches(OLD, Some(measured), OLD), Ok(true));
        assert_eq!(matches(OLD, Some(measured), &observed), Ok(true));
        assert_eq!(matches(OLD, None, &observed), Ok(false));
        let mut offset = 0_usize;
        let mut changed = 0_usize;
        for (before, after) in super::rows(OLD).unwrap().into_iter().zip(super::rows(&observed).unwrap()) {
            assert_eq!(before.len(), after.len());
            let end = offset.saturating_add(before.len());
            if before != after {
                changed = changed.saturating_add(1);
                let mut mixed = OLD.to_vec();
                mixed[offset..end].copy_from_slice(after);
                assert_eq!(matches(OLD, Some(measured), &mixed), Ok(false));
                let mut mixed = observed.clone();
                mixed[offset..end].copy_from_slice(before);
                assert_eq!(matches(OLD, Some(measured), &mixed), Ok(false));
            }
            offset = end.saturating_add(2);
        }
        assert_eq!(changed, 16);
        assert_eq!(offset, OLD.len());
    }

    #[test]
    fn a_two_way_guest_answers_wholly_one_way_or_the_other() {
        let measured = Measured { changes: CHANGES, two_ways: true, same: &[] };
        for (native, wanted) in [(GOLDEN, true), (NATIVE, true), (b"one=1\r\ntwo=7\r\nthree=3\r\nfour=4\r\n".as_slice(), false)] {
            assert_eq!(matches(GOLDEN, Some(measured), native), Ok(wanted));
        }
    }

    #[test]
    fn only_the_named_row_may_end_otherwise() {
        let same = [["two=".to_owned(), "9".to_owned(), "7".to_owned()]];
        let measured = Measured { changes: CHANGES, two_ways: false, same: &same };
        let text = String::from_utf8(NATIVE.to_vec()).unwrap();
        for (native, wanted) in [(text.clone(), true), (text.replace("two=7", "two=9"), true), (text.replace("two=7", "two=6"), false), (text.replace("one=1", "one=9"), false)] {
            assert_eq!(matches(GOLDEN, Some(measured), native.as_bytes()), Ok(wanted), "{native}");
        }
    }

    #[test]
    fn a_difference_shows_only_the_rows_between_the_common_ends() {
        assert_eq!(difference(b"a\nb\nc\n", b"a\nx\ny\nc\n"), "-2: b\n+2: x\n+3: y\n");
        assert_eq!(difference(b"a\n", b"a\n"), "");
        assert_eq!(difference(b"a\na\n", b"a\n"), "-2: a\n");
    }

    #[test]
    fn reports_the_effective_record_even_when_the_original_matches_exactly() {
        let measured = Measured { changes: CHANGES, two_ways: false, same: &[] };
        let report = diagnostic(GOLDEN, Some(measured), GOLDEN).unwrap();
        assert!(report.original_exact);
        assert_eq!((report.raw_bytes, report.expected_bytes, report.compared_bytes), (GOLDEN.len(), NATIVE.len(), GOLDEN.len()));
        assert_eq!(report.first, Some(ByteDifference { offset: 11, expected: Some(b'7'), observed: Some(b'2') }));
        assert!(report.lines.contains("-2: two=7\n"));
        assert!(report.lines.contains("+2: two=2\n"));
        assert_eq!(matches(GOLDEN, Some(measured), GOLDEN), Ok(false));
        let same = diagnostic(GOLDEN, Some(measured), NATIVE).unwrap();
        assert!(!same.original_exact);
        assert_eq!(same.first, None);
        assert!(same.lines.is_empty());
        assert_eq!(matches(GOLDEN, Some(measured), NATIVE), Ok(true));
    }

    #[test]
    fn reports_exact_bytes_when_the_lossy_lines_match() {
        for (golden, got, first) in [
            (b"a\r\n".as_slice(), b"a\n".as_slice(), ByteDifference { offset: 1, expected: Some(b'\r'), observed: Some(b'\n') }),
            (b"a\r\n", b"a", ByteDifference { offset: 1, expected: Some(b'\r'), observed: None }),
            (b"a\xff\r\n", b"a\xfe\r\n", ByteDifference { offset: 1, expected: Some(0xff), observed: Some(0xfe) }),
        ] {
            let report = diagnostic(golden, None, got).unwrap();
            assert_eq!(report.first, Some(first));
            assert!(!report.original_exact);
            assert!(report.lines.is_empty());
            assert!(report.to_string().contains("offset=1"));
            assert_eq!(matches(golden, None, got), Ok(false));
        }
    }

    #[test]
    fn diagnostic_uses_the_same_row_replacement_as_matching() {
        let same = [["two=".to_owned(), "9".to_owned(), "7".to_owned()]];
        let measured = Measured { changes: CHANGES, two_ways: false, same: &same };
        let allowed = String::from_utf8(NATIVE.to_vec()).unwrap().replace("two=7", "two=9");
        let report = diagnostic(GOLDEN, Some(measured), allowed.as_bytes()).unwrap();
        assert_eq!(report.first, None);
        assert_eq!(matches(GOLDEN, Some(measured), allowed.as_bytes()), Ok(true));
        let bad = allowed.replace("more=9", "more=0");
        let report = diagnostic(GOLDEN, Some(measured), bad.as_bytes()).unwrap();
        assert!(!report.lines.contains("two="));
        assert_eq!(matches(GOLDEN, Some(measured), bad.as_bytes()), Ok(false));
    }
}
