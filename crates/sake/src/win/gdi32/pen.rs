//! ペン: CreatePen・CreatePenIndirect と、GetObjectA のペン (LOGPEN)。
//!
//! 全て Windows 実機 (guest/stock.golden) で測った。ペンは LOGPEN の形 (線の種類、太さ、色) で持つ。
//! 作るときに Windows は線の種類 7 から 9 と幾何のペンの印 (PS_GEOMETRIC) を PS_SOLID (0) にし、負の太さを
//! 正にし、PS_NULL の色を 0 にする。色の上位のバイト (PALETTEINDEX・PALETTERGB と他の値) は変えない。
//! LOGPEN の太さの y は常に 0 (CreatePenIndirect の y は読まない)。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use kome::Resource;

use super::{Life, Object};
use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// ペンの関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "CreatePen", create_pen),
    api!(Gdi32, "CreatePenIndirect", create_pen_indirect),
    api!(Gdi32, "ExtCreatePen", ext_create_pen),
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
    /// 線の種類 (PS_SOLID 0 から PS_INSIDEFRAME 6、ExtCreatePen なら PS_ALTERNATE 8 と幾何の印も)。
    pub style: u32,
    /// 太さ (0 以上)。
    pub width: u32,
    /// 色 (COLORREF。上位のバイトも持つ)。
    pub color: u32,
    /// ExtCreatePen で作った PS_NULL でないペンなら真 (GetObjectA は EXTLOGPEN の形になる)。
    pub ext: bool,
}

impl Pen {
    /// 測った規則で作るペン。
    ///
    /// # 契約
    /// - 拒む: 測っていない線の種類 (0 から 9 と PS_GEOMETRIC の印の他) なら `None`
    /// - 後: 線の種類 7 から 9 と PS_GEOMETRIC の印は PS_SOLID、太さは絶対値、PS_NULL の色は 0 のペン @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, i32, u32) -> Option<Pen>)]
    pub const fn made(style: u32, width: i32, color: u32) -> Option<Self> {
        let kind = style & !PS_GEOMETRIC;
        if kind > MEASURED_STYLE {
            return None;
        }
        let style = if kind > PS_INSIDEFRAME || style & PS_GEOMETRIC != 0 { 0 } else { kind };
        let color = if style == PS_NULL { 0 } else { color };
        Some(Pen { style, width: width.unsigned_abs(), color, ext: false })
    }

    /// LOGPEN の 16 バイト (線の種類、太さの x と y (0)、色)。
    ///
    /// # 契約
    /// - 後: LOGPEN の 16 バイト @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(Self) -> [u8; 16])]
    pub fn logpen(self) -> [u8; 16] {
        let mut bytes = [0u8; 16];
        for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([self.style, self.width, 0, self.color]) {
            *slot = word.to_le_bytes();
        }
        bytes
    }
}

impl Pen {
    /// EXTLOGPEN の 24 バイト (線の種類、太さ、ブラシの種類 0、色、ハッチ 0、利用者の模様の数 0)。
    ///
    /// # 契約
    /// - 後: EXTLOGPEN の最初の 24 バイト @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(Self) -> [u8; 24])]
    pub fn extlogpen(self) -> [u8; 24] {
        let mut bytes = [0u8; 24];
        for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([self.style, self.width, 0, self.color, 0, 0]) {
            *slot = word.to_le_bytes();
        }
        bytes
    }
}

/// 測った規則でペンを作って登録する。
///
/// # 契約
/// - 拒む: 測っていない線の種類なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 測った規則のペンを作り、ハンドルを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, i32, u32) -> Result<Reply, End>)]
fn make(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, style: u32, width: i32, color: u32) -> Result<Reply, End> {
    let pen = Pen::made(style, width, color).ok_or(unsupported(api, Gdi32Case::UnmeasuredLineStyle))?;
    insert_pen(ctx, pen)
}

/// ペンを登録してハンドルを返す。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: ペンのハンドル (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
fn insert_pen(ctx: &mut Ctx<'_, '_, Gdi>, pen: Pen) -> Result<Reply, End> {
    let handle = ctx.dll_mut().insert(Object::Pen(pen, Life::Live)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: 測っていない線の種類なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 測った規則のペンを作り、ハンドルを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn create_pen(ctx: &mut Ctx<'_, '_, Gdi>, (style, width, color): (u32, u32, u32)) -> Result<Reply, End> {
    make(ctx, "CreatePen", style, width.cast_signed(), color)
}

/// # 契約
/// - 拒む: 測っていない線の種類なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 読めない LOGPEN は access violation。他は線の種類・太さの x・色から測った規則のペンを作り、ハンドルを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn create_pen_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (logical,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let bytes = match abi::read_value::<[u8; 16]>(ctx.core().process, ctx.env(), Va::new(logical)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let [s0, s1, s2, s3, w0, w1, w2, w3, _, _, _, _, c0, c1, c2, c3] = bytes;
    make(ctx, "CreatePenIndirect", u32::from_le_bytes([s0, s1, s2, s3]), i32::from_le_bytes([w0, w1, w2, w3]), u32::from_le_bytes([c0, c1, c2, c3]))
}

/// GDI の ExtCreatePen。化粧のペンは線の種類 0 から 5 と 8 (PS_ALTERNATE) で太さは 1 のみ、
/// 6・7・9 は ERROR_INVALID_PARAMETER (実機は CreatePen と違って 0 に直さない)。幾何のペン
/// (PS_GEOMETRIC) は太さに関わらず作れる。PS_NULL は色を 0 にし、GetObjectA は LOGPEN の形に
/// なる (他は EXTLOGPEN)。全て Windows 実機 (guest/stock.golden) で測った。
///
/// # 契約
/// - 拒む: 読めない LOGBRUSH、単色でないブラシ、利用者の模様の指定なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 化粧で種類や太さの合わないものは NULL と ERROR_INVALID_PARAMETER。他はペンを作ってハンドルを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn ext_create_pen(ctx: &mut Ctx<'_, '_, Gdi>, (style, width, brush, style_count, user_style): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "ExtCreatePen";
    if style_count != 0 || user_style != 0 {
        return Err(unsupported(API, Gdi32Case::UserStyle));
    }
    let [brush_style, color, _] = match abi::read_value::<[u32; 3]>(ctx.core().process, ctx.env(), Va::new(brush)).or_raise(at)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if brush_style != 0 {
        return Err(unsupported(API, Gdi32Case::NonSolidBrush));
    }
    let kind = style & 0xF;
    let geometric = style & PS_GEOMETRIC != 0;
    if !geometric {
        // 化粧のペン: 種類 0 から 5 と 8、太さは 1 のみ。
        if !(kind <= 5 || kind == 8) || style & !0xF != 0 || width != 1 {
            return ctx.fail(WinError::INVALID_PARAMETER, 0);
        }
    }
    let color = if kind == PS_NULL { 0 } else { color };
    insert_pen(ctx, Pen { style, width, color, ext: kind != PS_NULL })
}

/// GetObjectA のペン: LOGPEN を書く。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 出力先が NULL なら 16。大きさが 16 より小さければ何も書かずに 0。他は LOGPEN の 16 バイトを書いて 16 (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, Pen, u32, u32) -> Result<Reply, End>)]
pub(super) fn pen_object(ctx: &mut Ctx<'_, '_, Gdi>, pen: Pen, size: u32, out: u32) -> Result<Reply, End> {
    if pen.ext {
        // ExtCreatePen のペン (PS_NULL 以外): EXTLOGPEN。16 バイト (LOGPEN) では 0、24 バイトなら書いて 24。
        const EXTLOGPEN_LEN: u32 = 24;
        if out == 0 {
            return Ok(Reply::Return(EXTLOGPEN_LEN));
        }
        if size < EXTLOGPEN_LEN {
            return Ok(Reply::Return(0));
        }
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &pen.extlogpen()).or_unsupported("GetObjectA", Gdi32Case::UnwritableOut)?;
        return Ok(Reply::Return(EXTLOGPEN_LEN));
    }
    if out == 0 {
        return Ok(Reply::Return(LOGPEN_LEN));
    }
    if size < LOGPEN_LEN {
        return Ok(Reply::Return(0));
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &pen.logpen()).or_unsupported("GetObjectA", Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(LOGPEN_LEN))
}
