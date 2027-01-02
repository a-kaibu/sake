//! 実機の画素との差を、決めた画素にだけ許す比べ方。試験の照合と `native-guest sake` が同じものを使う。
//!
//! 一覧の一行目の欄が 4 つなら、語ごとの一覧。行は「出力の行 語 実機の語 sake の語」(行は 1 から、語は 0 から。語は空白・コンマ・コロンで区切る)
//! で、書いた語が書いた値に違う所だけを許し、値が変わる・増える・無くなるのは誤り。こたさんが Direct3D 7 の HAL の変換した三角形と線の
//! 3 画素 (2027-01-02、guest/d3d7halxf.apart) に限って認めた。欄が 3 つなら、次の差 1 の一覧。
//!
//! こたさんが、グラデーションのブラシの字 (2026-12-26) と円形グラデーションの塗り (2026-12-27) に限って認めた。許すのは一覧 (guest/<名前>.apart) の画素の差 1 だけで、一覧に無い画素の差、
//! 2 以上の差、差の無くなった画素 (一覧を直す) は誤り。一覧の行は「出力の行 画素 色の番号」(行は 1 から、他は 0 から)。
//!
//! 出力の画素の行は、空白に続く 6 桁の 16 進 (赤・緑・青) の並びで、` =` は前の画素の行と同じ。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::tool::at;

/// `guests` のゲスト `name` の一覧。一覧の無いゲストは `None`。
///
/// # Errors
///
/// 一覧を読めない。
pub fn listed(guests: &Path, name: &str) -> Result<Option<String>, String> {
    let path = guests.join(format!("{name}.apart"));
    match fs::read_to_string(&path) {
        Ok(list) => Ok(Some(list)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(at(&path)(error)),
    }
}

/// `got` が、`apart` の画素の差 1 を除いて `want` と同じか。
#[must_use]
pub fn agrees(got: &str, want: &str, apart: &str) -> bool {
    let found = match Form::of(apart) {
        Form::Words => worded(got, want),
        Form::Channels => differences(got, want),
    };
    found.is_some_and(|found| found == apart.lines().collect::<Vec<_>>())
}

/// 一覧の書き方。
enum Form {
    /// 語ごとに、実機と sake の値を書く。
    Words,
    /// 画素の色の番号を書き、差 1 を許す。
    Channels,
}

impl Form {
    fn of(apart: &str) -> Self {
        match apart.lines().next().map(|line| line.split(' ').count()) {
            Some(4) => Self::Words,
            _ => Self::Channels,
        }
    }
}

/// 違う語の一覧。行か語の数、区切りが違えば `None`。
fn worded(got: &str, want: &str) -> Option<Vec<String>> {
    const ENDS: [char; 3] = [' ', ',', ':'];
    let (got, want): (Vec<&str>, Vec<&str>) = (got.split("\r\n").collect(), want.split("\r\n").collect());
    if got.len() != want.len() {
        return None;
    }
    let mut found = Vec::new();
    for (number, (got, want)) in (1..).zip(got.into_iter().zip(want)) {
        if got == want {
            continue;
        }
        let (got, want): (Vec<&str>, Vec<&str>) = (got.split_inclusive(ENDS).collect(), want.split_inclusive(ENDS).collect());
        if got.len() != want.len() {
            return None;
        }
        for (column, (got, want)) in got.into_iter().zip(want).enumerate() {
            if got == want {
                continue;
            }
            let (word, expected) = (got.trim_end_matches(ENDS), want.trim_end_matches(ENDS));
            if got.strip_prefix(word) != want.strip_prefix(expected) {
                return None;
            }
            found.push(format!("{number} {column} {expected} {word}"));
        }
    }
    Some(found)
}

/// 画素の行の色。画素の行でなければ `None`。
fn pixels(line: &str) -> Option<Vec<[u8; 3]>> {
    line.strip_prefix(' ')?
        .split(' ')
        .map(|pixel| {
            let [_, red, green, blue] = u32::from_str_radix(pixel, 16).ok().filter(|_| pixel.len() == 6)?.to_be_bytes();
            Some([red, green, blue])
        })
        .collect()
}

/// ` =` の行を前の画素の行に戻した行。
fn expanded(text: &str) -> Vec<&str> {
    let mut before = " =";
    text.split("\r\n")
        .map(|line| {
            if line == " =" {
                return before;
            }
            if pixels(line).is_some() {
                before = line;
            }
            line
        })
        .collect()
}

/// 差 1 の画素の一覧。画素の他の違いか、2 以上の差があれば `None`。
fn differences(got: &str, want: &str) -> Option<Vec<String>> {
    let (got, want) = (expanded(got), expanded(want));
    if got.len() != want.len() {
        return None;
    }
    let mut found = Vec::new();
    for (number, (got, want)) in (1..).zip(got.into_iter().zip(want)) {
        if got == want {
            continue;
        }
        let (got, want) = (pixels(got)?, pixels(want)?);
        if got.len() != want.len() {
            return None;
        }
        for (column, (got, want)) in got.into_iter().zip(want).enumerate() {
            for (channel, (got, want)) in got.into_iter().zip(want).enumerate() {
                match got.abs_diff(want) {
                    0 => {}
                    1 => found.push(format!("{number} {column} {channel}")),
                    _ => return None,
                }
            }
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{agrees, listed};

    /// 一覧の画素の差 1 は許し、一覧に無い差、2 以上の差、無くなった差、画素の他の違いは拒む。
    #[test]
    fn only_the_listed_pixels_may_differ_by_one() {
            let want = "a\r\n 000000 808080\r\n =\r\n";
        assert!(agrees("a\r\n 000000 818080\r\n 000000 808080\r\n", want, "2 1 0"));
        for got in [
            // 一覧に無い差。
            "a\r\n 000000 818080\r\n 010000 808080\r\n",
            // 一覧の画素でも 2 の差。
            "a\r\n 000000 828080\r\n 000000 808080\r\n",
            // 無くなった差。
            "a\r\n 000000 808080\r\n =\r\n",
            // 画素の他の違い。
            "b\r\n 000000 818080\r\n 000000 808080\r\n",
            "a\r\n 000000 818080\r\n",
        ] {
            assert!(!agrees(got, want, "2 1 0"), "{got:?}");
        }
    }

    /// 語ごとの一覧は、書いた語の書いた値だけを許し、別の値、別の語の差、無くなった差、区切りの違いを拒む。
    #[test]
    fn only_the_listed_words_may_differ_as_written() {
        let want = "a:00ff00,00807f00 b\r\n";
        let list = "1 2 00807f00 007f7f00";
        assert!(agrees("a:00ff00,007f7f00 b\r\n", want, list));
        for got in ["a:00ff00,007e7f00 b\r\n", "a:01ff00,007f7f00 b\r\n", "a:00ff00,00807f00 b\r\n", "a:00ff00,007f7f00,b\r\n", "a:00ff00,007f7f00 b\r\nc\r\n"] {
            assert!(!agrees(got, want, list), "{got:?}");
        }
    }

    /// 一覧はゲストの名前のファイルから読み、無いゲストは全ての画素を比べる。
    #[test]
    fn a_guest_has_the_list_of_its_name() {
        let guests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../guest");
        assert!(matches!(listed(&guests, "d2dgradtext"), Ok(Some(_))));
        assert_eq!(listed(&guests, "hello"), Ok(None));
    }
}
