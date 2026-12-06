//! フォント: 標準のフォントと、GetObjectA のフォント (LOGFONTA)。
//!
//! 全て Windows 実機 (guest/stock.golden、1252 の CI の画面) で測った。GetObjectA は大きさ 28 から 124 なら
//! LOGFONTA (60 バイト) をその大きさまで書いて、大きさをそのまま返す。名前の NUL の後ろと、60 バイトより後ろは、
//! Windows では前に使ったスタックの残り (実行ごとに違う値) を書く。sake はそこを 0 で埋める (スタックの残りの
//! 一つの値)。

use super::api::write_guest;
use crate::end::End;
use crate::win::api::unsupported;
use crate::win::{Env, Reply, Windows};

/// LOGFONTA の大きさ。
pub const LOGFONT_LEN: u32 = 60;
/// LOGFONTA の名前の前の部分の大きさ (高さから lfPitchAndFamily まで)。
const HEADER_LEN: u32 = 28;
/// GetObjectA で測った最も大きい大きさ。
const MEASURED_MAX: u32 = 124;
/// LOGFONTA の名前の欄の大きさ。
pub const FACE_LEN: usize = 32;

/// 論理フォント (LOGFONTA の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Font {
    /// 名前の前の 7 語 (高さ、幅、傾き 2 つ、太さ、4 つの印のバイト、4 つの精度と形のバイト)。
    pub header: [u32; 7],
    /// 名前の 31 バイト (後ろを NUL で埋める。LOGFONTA の名前の欄の最後の NUL は含まない)。
    pub face: [u8; FACE_LEN - 1],
}

impl Font {
    /// LOGFONTA の 60 バイト (名前の NUL の後ろは 0)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 名前の前の 7 語と、NUL で終わり 0 で埋めた名前の 60 バイト @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    pub fn logfont(&self) -> [u8; 60] {
        let mut bytes = [0u8; 60];
        let (head, face) = bytes.split_at_mut(28);
        for (slot, word) in head.as_chunks_mut::<4>().0.iter_mut().zip(self.header) {
            *slot = word.to_le_bytes();
        }
        for (slot, byte) in face.iter_mut().zip(self.face) {
            *slot = byte;
        }
        bytes
    }
}

/// GetObjectA のフォント: LOGFONTA を大きさの分まで書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 出力先が NULL で 0 でない大きさ、28 より小さいか 124 より大きい大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら 60。他は LOGFONTA (60 バイトより後ろは 0) を大きさの分まで書いて大きさを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn font_object(win: &Windows, env: &mut Env<'_>, font: &Font, size: u32, out: u32) -> Result<Reply, End> {
    const API: &str = "GetObjectA";
    if out == 0 {
        if size != 0 {
            return Err(unsupported(API, "フォントの出力先が NULL で 0 でない大きさ"));
        }
        return Ok(Reply::Return(LOGFONT_LEN));
    }
    if !(HEADER_LEN..=MEASURED_MAX).contains(&size) {
        return Err(unsupported(API, "フォントに 28 より小さいか 124 より大きい大きさ"));
    }
    let logfont = font.logfont();
    let shown: Vec<u8> = logfont.iter().copied().chain(core::iter::repeat(0)).zip(0..size).map(|(byte, _)| byte).collect();
    if !write_guest(win, env, out, &shown)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(size))
}
