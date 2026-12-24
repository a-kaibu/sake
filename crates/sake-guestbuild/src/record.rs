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

#[cfg(test)]
mod tests {
    use super::{Measured, difference, matches, measured_there};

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
}
