//! ペン: CreatePen・CreatePenIndirect と、GetObjectA のペン (LOGPEN)。
//!
//! 全て Windows 実機 (guest/stock.golden) で測った。ペンは LOGPEN の形 (線の種類、太さ、色) で持つ。
//! 作るときに Windows は線の種類 7 から 9 と幾何のペンの印 (PS_GEOMETRIC) を PS_SOLID (0) にし、負の太さを
//! 正にし、PS_NULL の色を 0 にする。色の上位のバイト (PALETTEINDEX・PALETTERGB と他の値) は変えない。
//! LOGPEN の太さの y は常に 0 (CreatePenIndirect の y は読まない)。

use kome::Resource;

use super::api::write_guest;
use super::{Life, Object};
use crate::end::End;
use crate::win::api::{Api, At, api, read_bytes, unsupported};
use crate::win::{Env, Reply, Windows};

/// ペンの関数。
pub static APIS: [Api; 2] = [
    api!("gdi32", "CreatePen", create_pen, 3),
    api!("gdi32", "CreatePenIndirect", create_pen_indirect, 1),
];

/// PS_NULL (何も描かないペン)。
pub const PS_NULL: u32 = 5;
/// PS_INSIDEFRAME (作ったときに残る最後の線の種類)。
const PS_INSIDEFRAME: u32 = 6;
/// 測った線の種類の上限 (7 から 9 は PS_SOLID になる)。
const MEASURED_STYLE: u32 = 9;
/// PS_GEOMETRIC (幾何のペンの印。作ったペンからは消える)。
const PS_GEOMETRIC: u32 = 0x0001_0000;
/// LOGPEN の大きさ。
pub const LOGPEN_LEN: u32 = 16;

/// ペン (LOGPEN の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pen {
    /// 線の種類 (PS_SOLID 0 から PS_INSIDEFRAME 6)。
    pub style: u32,
    /// 太さ (0 以上)。
    pub width: u32,
    /// 色 (COLORREF。上位のバイトも持つ)。
    pub color: u32,
}

impl Pen {
    /// 測った規則で作るペン。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 測っていない線の種類 (0 から 9 と PS_GEOMETRIC の印の他) なら `None`
    /// - 後: 線の種類 7 から 9 と PS_GEOMETRIC の印は PS_SOLID、太さは絶対値、PS_NULL の色は 0 のペン @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    pub fn made(style: u32, width: i32, color: u32) -> Option<Pen> {
        let kind = style & !PS_GEOMETRIC;
        if kind > MEASURED_STYLE {
            return None;
        }
        let style = if kind > PS_INSIDEFRAME || style & PS_GEOMETRIC != 0 { 0 } else { kind };
        let color = if style == PS_NULL { 0 } else { color };
        Some(Pen { style, width: width.unsigned_abs(), color })
    }

    /// LOGPEN の 16 バイト (線の種類、太さの x と y (0)、色)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: LOGPEN の 16 バイト @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    pub fn logpen(self) -> [u8; 16] {
        let mut bytes = [0u8; 16];
        for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([self.style, self.width, 0, self.color]) {
            *slot = word.to_le_bytes();
        }
        bytes
    }
}

/// 測った規則でペンを作って登録する。
///
/// # 契約
/// - 前: なし
/// - 拒む: 測っていない線の種類なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 測った規則のペンを作り、ハンドルを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn make(win: &mut Windows, api: &'static str, style: u32, width: i32, color: u32) -> Result<Reply, End> {
    let pen = Pen::made(style, width, color).ok_or(unsupported(api, "測っていない線の種類"))?;
    let handle = win.gdi.insert(Object::Pen(pen, Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: 測っていない線の種類なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 測った規則のペンを作り、ハンドルを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_pen(win: &mut Windows, _: &mut Env<'_>, _: At, [style, width, color]: [u32; 3]) -> Result<Reply, End> {
    make(win, "CreatePen", style, width.cast_signed(), color)
}

/// # 契約
/// - 前: なし
/// - 拒む: 測っていない線の種類なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 読めない LOGPEN は access violation。他は線の種類・太さの x・色から測った規則のペンを作り、ハンドルを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
fn create_pen_indirect(win: &mut Windows, env: &mut Env<'_>, at: At, [logical]: [u32; 1]) -> Result<Reply, End> {
    let bytes = match read_bytes::<16>(win, env, at, logical)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let [s0, s1, s2, s3, w0, w1, w2, w3, _, _, _, _, c0, c1, c2, c3] = bytes;
    make(win, "CreatePenIndirect", u32::from_le_bytes([s0, s1, s2, s3]), i32::from_le_bytes([w0, w1, w2, w3]), u32::from_le_bytes([c0, c1, c2, c3]))
}

/// GetObjectA のペン: LOGPEN を書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 書けない出力先なら `End`
/// - 後: 出力先が NULL なら 16。大きさが 16 より小さければ何も書かずに 0。他は LOGPEN の 16 バイトを書いて 16 (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn pen_object(win: &Windows, env: &mut Env<'_>, pen: Pen, size: u32, out: u32) -> Result<Reply, End> {
    if out == 0 {
        return Ok(Reply::Return(LOGPEN_LEN));
    }
    if size < LOGPEN_LEN {
        return Ok(Reply::Return(0));
    }
    if !write_guest(win, env, out, &pen.logpen())? {
        return Err(unsupported("GetObjectA", "書けない出力先"));
    }
    Ok(Reply::Return(LOGPEN_LEN))
}
