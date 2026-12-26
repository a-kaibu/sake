//! 実機の画素との差 1 を、決めた画素にだけ許す比べ方。
//!
//! こたさんがグラデーションのブラシの字に限って認めた (2026-12-26)。許すのは一覧 (guest/*.apart) の画素の差 1 だけで、一覧に無い画素の差、
//! 2 以上の差、差の無くなった画素 (一覧を直す) は誤り。
//!
//! 出力の画素の行は、空白に続く 6 桁の 16 進 (赤・緑・青) の並びで、` =` は前の画素の行と同じ。

use sake::run::CodePage;

use super::scenario::Measured;

/// 一覧のあるゲストの一覧。行は「出力の行 画素 色の番号」(行は 1 から、他は 0 から)。
pub fn listed(name: &str) -> Option<&'static str> {
    (name == "d2dgradtext").then_some(include_str!("../../../../guest/d2dgradtext.apart"))
}

/// 一覧の画素の差 1 を許して比べる実機の出力。
pub struct Apart {
    /// 実機の出力。
    pub golden: &'static [u8],
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// 一覧。
    pub apart: &'static str,
}

impl Measured for Apart {
    fn measured(&self) -> (&[u8], CodePage) {
        (self.golden, self.code_page)
    }

    fn agrees(&self, got: &str, want: &str) -> bool {
        differences(got, want).is_some_and(|found| found == self.apart.lines().collect::<Vec<_>>())
    }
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

/// 一覧の画素の差 1 は許し、一覧に無い差、2 以上の差、無くなった差、画素の他の違いは拒む。
#[test]
fn only_the_listed_pixels_may_differ_by_one() {
    let apart = Apart { golden: b"", code_page: CodePage::Western, apart: "2 1 0" };
    let want = "a\r\n 000000 808080\r\n =\r\n";
    assert!(apart.agrees("a\r\n 000000 818080\r\n 000000 808080\r\n", want));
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
        assert!(!apart.agrees(got, want), "{got:?}");
    }
}
