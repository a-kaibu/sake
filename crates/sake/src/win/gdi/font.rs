//! フォント: 論理フォントを作る CreateFontIndirectA と、GetObjectA のフォント (LOGFONTA)。
//!
//! 全て Windows 実機 (guest/fonts.golden と guest/stock.golden、1252 の CI の画面) で測った:
//! - CreateFontIndirectA は LOGFONTA の名前の前の 28 バイトを値を確かめずにそのまま覚え (高さ 0・負の幅・太さ 1001・
//!   -1、印のバイト 2・0x80・0xFF、精度と品質の 0xFF も)、名前は最初の NUL まで、多くても 31 バイト (32 バイトの名前は
//!   31 バイトに切る) を覚える。同じ LOGFONTA からでも別のハンドルを作る。NULL は最後のエラーを変えずに NULL。
//! - GetObjectA は大きさ 60 (LOGFONTA) と 92 (LOGFONTW の大きさ) なら名前の前の 28 バイトと、名前を NUL まで書いて
//!   60 を返す (NUL の後ろは書かない)。他の 27 から 124 の大きさは LOGFONTA をその大きさまで書いて、大きさをそのまま
//!   返す。名前の NUL の後ろと 60 バイトより後ろは、Windows では前に使ったスタックの残り (実行ごとに違う値) を
//!   書く。sake はそこを 0 で埋める (スタックの残りの一つの値)。大きさ 0 は何も書かずに 0、出力先が NULL なら
//!   大きさ 0 と 60 で 60。最後のエラーは変えない。

use super::api::write_guest;
use super::Object;
use crate::end::End;
use crate::win::api::{Api, At, api, read_bytes, unsupported};
use crate::win::{Env, Reply, Windows};
use kome::Resource;

/// 論理フォントを作る関数。
pub static APIS: [Api; 1] = [
    api!("gdi32", "CreateFontIndirectA", create_font_indirect_a, 1),
];

/// LOGFONTA の大きさ。
pub const LOGFONT_LEN: u32 = 60;
/// LOGFONTA の名前の前の部分の大きさ (高さから lfPitchAndFamily まで)。
const HEADER_LEN: usize = 28;
/// GetObjectA で測った最も小さい大きさと最も大きい大きさ (0 の他)。
const MEASURED_MIN: u32 = 27;
const MEASURED_MAX: u32 = 124;
/// GetObjectA が名前を NUL まで書いて 60 を返す大きさ (LOGFONTA と LOGFONTW の大きさ)。
const WHOLE_SIZES: [u32; 2] = [LOGFONT_LEN, 92];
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
        let (head, face) = bytes.split_at_mut(HEADER_LEN);
        for (slot, word) in head.as_chunks_mut::<4>().0.iter_mut().zip(self.header) {
            *slot = word.to_le_bytes();
        }
        for (slot, byte) in face.iter_mut().zip(self.face) {
            *slot = byte;
        }
        bytes
    }

    /// LOGFONTA の 60 バイトから。名前は最初の NUL まで、多くても 31 バイト。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 名前の前の 7 語と、名前の最初の NUL の前の (多くても 31 の) バイト。後ろは 0 @test(the_fonts_scenario_translated_matches_windows)
    #[must_use]
    pub fn from_logfont(bytes: &[u8; 60]) -> Font {
        let (head, face) = bytes.split_at(HEADER_LEN);
        let mut header = [0u32; 7];
        for (word, slot) in header.iter_mut().zip(head.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*slot);
        }
        let mut kept = [0u8; FACE_LEN - 1];
        for (slot, &byte) in kept.iter_mut().zip(face) {
            if byte == 0 {
                break;
            }
            *slot = byte;
        }
        Font { header, face: kept }
    }

    /// 名前の NUL までのバイトの数 (NUL を含む)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 名前の最初の 0 の位置に 1 を足した数 (31 バイトの名前は 32) @test(the_fonts_scenario_translated_matches_windows)
    #[must_use]
    pub fn face_len(&self) -> usize {
        let mut len = 0usize;
        for &byte in &self.face {
            if byte == 0 {
                break;
            }
            len = len.saturating_add(1);
        }
        len.saturating_add(1)
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`。kome の失敗なら `End`
/// - 後: NULL なら NULL (最後のエラーは変えない)。他は LOGFONTA を [`Font::from_logfont`] で覚えた新しいフォントのハンドル。読めなければ access violation @test(the_fonts_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 読むために借りる。オブジェクトを足す前に止まれば何も変えない
fn create_font_indirect_a(win: &mut Windows, env: &mut Env<'_>, at: At, [logfont]: [u32; 1]) -> Result<Reply, End> {
    if logfont == 0 {
        return Ok(Reply::Return(0));
    }
    let bytes = match read_bytes::<60>(win, env, at, logfont)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let handle = win.gdi.insert(Object::Font(Font::from_logfont(&bytes))).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// GetObjectA のフォント: LOGFONTA を大きさの分まで書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 出力先が NULL で 0 と 60 でない大きさ、1 から 26 か 124 より大きい大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら 60。大きさ 0 は何も書かずに 0。60 と 92 は名前の前の 28 バイトと名前を NUL まで書いて 60。他は LOGFONTA (60 バイトより後ろは 0) を大きさの分まで書いて大きさを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows) @test(the_fonts_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn font_object(win: &Windows, env: &mut Env<'_>, font: &Font, size: u32, out: u32) -> Result<Reply, End> {
    const API: &str = "GetObjectA";
    if out == 0 {
        if size != 0 && size != LOGFONT_LEN {
            return Err(unsupported(API, "フォントの出力先が NULL で 0 と 60 でない大きさ"));
        }
        return Ok(Reply::Return(LOGFONT_LEN));
    }
    if size == 0 {
        return Ok(Reply::Return(0));
    }
    if !(MEASURED_MIN..=MEASURED_MAX).contains(&size) {
        return Err(unsupported(API, "フォントに 1 から 26 か 124 より大きい大きさ"));
    }
    let logfont = font.logfont();
    let (shown, answer): (Vec<u8>, u32) = if WHOLE_SIZES.contains(&size) {
        (logfont.get(..HEADER_LEN.saturating_add(font.face_len())).unwrap_or(&logfont).to_vec(), LOGFONT_LEN)
    } else {
        (logfont.iter().copied().chain(core::iter::repeat(0)).zip(0..size).map(|(byte, _)| byte).collect(), size)
    };
    if !write_guest(win, env, out, &shown)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(answer))
}
