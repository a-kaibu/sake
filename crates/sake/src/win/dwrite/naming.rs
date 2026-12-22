//! 模倣した書体の名前の規則: 英語の名前の語から、太さと傾きの語を作り直す。
//!
//! Windows 実機 (guest/dwfonts.golden と guest/dwfonts.ja-golden の全ての家族の模倣した書体と、guest/dwsim.golden の太く模倣した全ての家族) に一致する。

use super::fonts::{BOLD, OBLIQUE};

/// 普通の太さと立体を表す語。模倣した名前には書かない。
const PLAIN: [&str; 2] = ["Regular", "Roman"];
/// 太字の模倣で消える太さの語。
const LIGHTER: [&str; 3] = ["Light", "ExtraLight", "Medium"];

/// 名前 `name` の書体に模倣 `simulations` を足した書体の名前。
///
/// # 契約
/// - 後: [`PLAIN`] の語を除き、太字なら [`LIGHTER`] の語も除いて Bold を、斜体なら Oblique を終わりに足した語の並び @test(the_table_names_follow_the_rule) @test(sake::guests dwsim::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印はどの並びでも (場合を分けるだけ)
#[flux_rs::spec(fn(&str, u32) -> String)]
pub(super) fn simulated(name: &str, simulations: u32) -> String {
    let bold = simulations & BOLD != 0;
    let mut words: Vec<&str> = Vec::new();
    for word in name.split(' ') {
        if !PLAIN.contains(&word) && !(bold && LIGHTER.contains(&word)) {
            words.push(word);
        }
    }
    if bold {
        words.push("Bold");
    }
    if simulations & OBLIQUE != 0 {
        words.push("Oblique");
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use crate::win::dwrite::fonts::{FontRow, JAPANESE, Look, WESTERN, texts};

    /// 表の全ての模倣した書体の名前と形は、同じファイルの同じ番号の模倣していない書体から作れる。
    #[test]
    fn the_table_names_follow_the_rule() {
        let mut checked = 0;
        for family in WESTERN.shapes.iter().chain(JAPANESE.shapes) {
            for row in family.fonts.iter().filter(|row| row.simulations != 0) {
                let made = |base: &'static FontRow| {
                    let look = Look { row: base, added: row.simulations };
                    look.names() == texts(row.names) && look.shape() == row.shape
                };
                assert!(family.fonts.iter().any(|base| base.simulations == 0 && base.instance == row.instance && made(base)), "{row:?}");
                checked += 1;
            }
        }
        assert!(checked > 0);
    }
}
