//! メニューの書体: 名前の文字の幅と高さ。全て Windows 実機で測った。
//!
//! - 1252 (CI の Windows): guest/menu.golden の SAKECHARS の一文字ずつの項目。
//! - 932 (日本語版 Windows の 808、Yu Gothic UI の 12 ピクセル): guest/menuchars.ja-golden の 932 の全ての文字 (外字を除く)。
//!   `&` は次の文字の下線の印で幅が無く (終わりの `&` も)、`&&` は `&` を一つ描く。タブには幅が無い。
//! - 隣り合う文字の組の字詰め: guest/menupairs.golden (1252)・menupairs.ja-golden (932)。932 の漢字の組には無い (guest/menukanji.txt)。
//! - 名前の幅は描く文字の幅の和から、組の字詰めを引いた幅。既定の処理の前の UAHMEASUREMENUITEM の高さも書体で違う (16 と 18)。

use super::LAYOUT;
use crate::end::End;
use crate::run::CodePage;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;

include!(concat!(env!("OUT_DIR"), "/menu_table.rs"));

/// 測ったメニューの書体。既定の ANSI コードページからだけ選ぶ ([`MenuFont::of`])。
#[derive(Debug)]
pub struct MenuFont {
    /// 文字 (UTF-16) と幅。文字の順。
    chars: &'static [(u16, u16)],
    /// 隣り合って描く文字の組と、字詰めで狭くなる幅。組の順。
    pairs: &'static [((u16, u16), u16)],
    /// 既定の処理の前の UAHMEASUREMENUITEM の高さ。
    height_before: i32,
}

impl MenuFont {
    /// 既定の ANSI コードページ `pages` の Windows のメニューの書体。
    ///
    /// # 契約
    /// - 後: 932 なら日本語版 Windows、1252 なら CI の Windows で測った書体 @test(sake::guests menu_matches_japanese_windows) @test(sake::guests menu::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: コードページはどれも表がある
    #[flux_rs::spec(fn(CodePage) -> &MenuFont)]
    pub fn of(pages: CodePage) -> &'static Self {
        match pages {
            CodePage::Japanese => &JAPANESE,
            CodePage::Western => &WESTERN,
        }
    }

    /// 既定の処理の前の UAHMEASUREMENUITEM の高さ。
    ///
    /// # 契約
    /// - 後: 測った高さ @test(sake::guests menu_matches_japanese_windows) @test(sake::guests menu::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 測った表の値を返すだけ
    #[flux_rs::spec(fn(&Self) -> i32)]
    pub const fn height_before(&self) -> i32 {
        self.height_before
    }

    /// 描く文字 `unit` の幅。
    ///
    /// # 契約
    /// - 拒む: 表に無い文字 (幅を測っていない文字) なら `End`
    /// - 後: 測った幅 @test(sake::guests menuchars_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16) -> Result<u16, End>)]
    fn advance(&self, unit: u16) -> Result<u16, End> {
        let found = self.chars.binary_search_by_key(&unit, |&(code, _)| code).ok();
        found.and_then(|at| self.chars.get(at)).map(|&(_, width)| width).ok_or(unsupported(LAYOUT, User32Case::UnmeasuredCharWidth))
    }

    /// 続けて描く文字 `before`・`unit` の字詰めで狭くなる幅。
    ///
    /// # 契約
    /// - 後: 測った組の幅。表に無い組は 0 @test(sake::guests menupairs_matches_japanese_windows) @test(sake::guests menupairs::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u16, u16) -> u16)]
    fn closer(&self, before: u16, unit: u16) -> u16 {
        let found = self.pairs.binary_search_by_key(&(before, unit), |&(pair, _)| pair).ok();
        found.and_then(|at| self.pairs.get(at)).map_or(0, |&(_, closer)| closer)
    }

    /// 名前 `text` の幅。
    ///
    /// # 契約
    /// - 拒む: 幅を測っていない文字があれば `End`
    /// - 後: 描く文字 ([`drawn`]) の幅の和から、続けて描く文字の組の字詰め (間の下線の印は組を分けない) を引いた幅 @test(sake::guests menupairs_matches_japanese_windows) @test(sake::guests menupairs::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&Self, &[u16]) -> Result<i32, End>)]
    pub fn text_width(&self, text: &[u16]) -> Result<i32, End> {
        let mut width: i32 = 0;
        let mut after_mark = false;
        let mut before = None;
        for &unit in text {
            let (next, draws) = drawn(after_mark, unit);
            after_mark = next;
            if draws {
                let closer = before.map_or(0, |before| self.closer(before, unit));
                width = width.saturating_add(i32::from(self.advance(unit)?)).saturating_sub(i32::from(closer));
                before = Some(unit);
            }
        }
        Ok(width)
    }
}

/// 下線の印の文字 `&`。
pub(in crate::win::user32) const AMPERSAND: u16 = 0x26;

/// 名前の次の文字 `unit` を描くかと、その次の文字の前に下線の印があるか。`after_mark` は `unit` の直前が下線の印の `&` か。
///
/// # 契約
/// - 後: 印の後でない `&` だけが印 (描かない)。他の文字と、印の後の `&` は描き、次は印の後でない (Windows 実機 guest/menuchars.ja-golden の text.amp の行) @kani(user_menu_mark)
///
/// 篩型で絞らない: 文字はどの値でも
#[flux_rs::spec(fn(bool, u16) -> (bool, bool))]
pub(in crate::win::user32) const fn drawn(after_mark: bool, unit: u16) -> (bool, bool) {
    let mark = unit == AMPERSAND && !after_mark;
    (mark, !mark)
}

#[cfg(test)]
mod tests;
