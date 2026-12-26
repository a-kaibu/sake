//! ペン: CreatePen・CreatePenIndirect と、GetObjectA のペン (LOGPEN)。
//!
//! 全て Windows 実機 (guest/stock.golden) で測った。ペンは LOGPEN の形 (線の種類、太さ、色) で持つ。
//! 作るときに Windows は線の種類 7 から 9 と幾何のペンの印 (PS_GEOMETRIC) を PS_SOLID (0) にし、負の太さを
//! 正にし、PS_NULL の色を 0 にする。色の上位のバイト (PALETTEINDEX・PALETTERGB と他の値) は変えない。
//! LOGPEN の太さの y は常に 0 (CreatePenIndirect の y は読まない)。

use sake_save::Save;
use sake_num::Clamped as _;
use sake_raster::gdi::styled::{USER_RUNS, UserRuns};
use sake::win::args::{Color, Extent, Flags, Hbrush, Number};
use crate::colorref::ColorRef;
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use kome::Resource;

use super::Object;
use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use crate::Gdi;

/// ペンかフォントか色空間が消されたか。
///
/// DC に選んだまま DeleteObject したペンは、Windows では TRUE を返した後もペンのまま残り
/// (GetObjectType は 1)、もう一度の DeleteObject は FALSE (選ぶのをやめた後も同じ)。DeleteObject したフォントは選んで
/// いてもいなくても GetObjectType が 6 のまま残り、選べない (guest/fontselect.golden)。消した色空間も GetObjectType が 14 のまま残る
/// (guest/colorsp.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Life {
    /// 使える。
    #[save(1)]
    Live,
    /// 消した。
    #[save(2)]
    Deleted,
}

/// ペンの関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "CreatePen", create_pen),
    api!(Gdi32, "CreatePenIndirect", create_pen_indirect),
    api!(Gdi32, "ExtCreatePen", ext_create_pen),
];

/// PS_USERSTYLE (利用者の模様)。
const PS_USERSTYLE: u32 = 7;
/// PS_NULL (何も描かないペン)。
pub const PS_NULL: u32 = 5;
/// PS_INSIDEFRAME (作ったときに残る最後の線の種類)。
const PS_INSIDEFRAME: u32 = 6;
/// 測った線の種類の上限 (7 から 9 は PS_SOLID になる)。
const MEASURED_STYLE: u32 = 9;
/// PS_GEOMETRIC (幾何のペンの印。作ったペンからは消える)。
pub(super) const PS_GEOMETRIC: u32 = 0x0001_0000;
/// LOGPEN の大きさ。
pub const LOGPEN_LEN: u32 = 16;

/// ペン (LOGPEN の形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pen {
    /// 線の種類 (PS_SOLID 0 から PS_INSIDEFRAME 6、ExtCreatePen なら PS_ALTERNATE 8 と幾何の印も)。
    #[save(1)]
    pub style: u32,
    /// 太さ (0 以上)。
    #[save(2)]
    pub width: u32,
    /// 色 (COLORREF。上位のバイトも持つ)。
    #[save(3)]
    pub color: ColorRef,
    /// ExtCreatePen で作った PS_NULL でないペンなら真 (GetObjectA は EXTLOGPEN の形になる)。
    #[save(4)]
    pub ext: bool,
    /// PS_USERSTYLE の長さの並び。
    #[save(5, absent = UserRuns::NONE)]
    pub user: UserRuns,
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
    pub const fn made(style: u32, width: i32, color: ColorRef) -> Option<Self> {
        let kind = style & !PS_GEOMETRIC;
        if kind > MEASURED_STYLE {
            return None;
        }
        let style = if kind > PS_INSIDEFRAME || style & PS_GEOMETRIC != 0 { 0 } else { kind };
        let color = if style == PS_NULL { ColorRef::new(0) } else { color };
        Some(Pen { style, width: width.unsigned_abs(), color, ext: false, user: UserRuns::NONE })
    }

    /// LOGPEN の 16 バイト (線の種類、太さの x と y (0)、色)。
    ///
    /// # 契約
    /// - 後: LOGPEN の 16 バイト @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    pub fn logpen(self) -> [u8; 16] {
        let mut bytes = [0u8; 16];
        for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip([self.style, self.width, 0, self.color.word()]) {
            *slot = word.to_le_bytes();
        }
        bytes
    }
}

impl Pen {
    /// EXTLOGPEN (線の種類、太さ、ブラシの種類 0、色、ハッチ 0、利用者の模様の数と長さ)。
    ///
    /// # 契約
    /// - 後: 模様の無いペンは 24 バイト、模様のあるペンは 24 バイトに長さごとの 4 バイト @test(the_stock_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    pub fn extlogpen(self) -> Vec<u8> {
        let count = u32::clamped(self.user.given().len());
        [self.style, self.width, 0, self.color.word(), 0, count].iter().chain(self.user.given()).flat_map(|word| word.to_le_bytes()).collect()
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
    let pen = Pen::made(style, width, ColorRef::new(color)).ok_or(unsupported(api, Gdi32Case::UnmeasuredLineStyle))?;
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
    let handle = ctx.dll_mut().insert(Object::Pen(pen)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: 測っていない線の種類なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 測った規則のペンを作り、ハンドルを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Flags, Extent, Color)) -> Result<Reply, End>)]
fn create_pen(ctx: &mut Ctx<'_, '_, Gdi>, (style, width, color): (Flags, Extent, Color)) -> Result<Reply, End> {
    make(ctx, "CreatePen", style.0, width.0, color.0)
}

/// # 契約
/// - 拒む: 測っていない線の種類なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 読めない LOGPEN は access violation。他は線の種類・太さの x・色から測った規則のペンを作り、ハンドルを返す (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Va,)) -> Result<Reply, End>)]
fn create_pen_indirect(ctx: &mut Ctx<'_, '_, Gdi>, (logical,): (Va,)) -> Result<Reply, End> {
    let bytes = match ctx.read_or_raise::<[u8; 16]>(logical)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let [s0, s1, s2, s3, w0, w1, w2, w3, _, _, _, _, c0, c1, c2, c3] = bytes;
    make(ctx, "CreatePenIndirect", u32::from_le_bytes([s0, s1, s2, s3]), i32::from_le_bytes([w0, w1, w2, w3]), u32::from_le_bytes([c0, c1, c2, c3]))
}

/// GDI の ExtCreatePen。化粧のペンは線の種類 0 から 4、7 (PS_USERSTYLE)、8 (PS_ALTERNATE) で太さは 1 のみ、
/// PS_NULL は太さを問わない。6 と 9 は ERROR_INVALID_PARAMETER (実機は CreatePen と違って 0 に直さない)。
/// 幾何のペン (PS_GEOMETRIC) は、破線の種類 (1 から 4) が太さ 0 で作れず、8 と 9 は無い。利用者の模様は 1 個から
/// 16 個の長さで、化粧のペンは 0 の長さを置けない。PS_NULL は色 0・太さ 1 の LOGPEN の形になる (他は EXTLOGPEN)。
/// Windows 実機 (guest/stock.golden と guest/gdiwidedash.golden) で測った。
///
/// # 契約
/// - 拒む: 読めない LOGBRUSH か単色でないブラシなら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 化粧で種類や太さの合わないものは NULL と ERROR_INVALID_PARAMETER。他はペンを作ってハンドルを返す (最後のエラーは変えない) @test(sake::guests gdiwidedash::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Flags, Extent, Hbrush, Number, Va)) -> Result<Reply, End>)]
fn ext_create_pen(ctx: &mut Ctx<'_, '_, Gdi>, (style, width, brush, style_count, user_style): (Flags, Extent, Hbrush, Number, Va)) -> Result<Reply, End> {
    const API: &str = "ExtCreatePen";
    let kind = style.0 & 0xF;
    let geometric = style.0 & PS_GEOMETRIC != 0;
    let user = if kind == PS_USERSTYLE {
        // 利用者の模様: 長さは 1 個から 16 個。
        let count = sake_num::host_len(style_count.0);
        // 個数 0 で並びを渡すと、最後のエラーを変えずに NULL。
        if count == 0 && user_style.get() != 0 {
            return Ok(Reply::Return(0));
        }
        if count == 0 || count > USER_RUNS || user_style.get() == 0 {
            return ctx.fail(WinError::INVALID_PARAMETER, 0);
        }
        // 並びは個数の分だけ読む。
        let words = match ctx.read_vec_or_raise(user_style, count.saturating_mul(4))? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        let lengths: Vec<u32> = words.as_chunks::<4>().0.iter().map(|&word| u32::from_le_bytes(word)).collect();
        match UserRuns::new(&lengths) {
            // 化粧のペンの長さに 0 は置けない。
            Some(user) if geometric || !lengths.contains(&0) => user,
            Some(_) | None => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        }
    } else if style_count.0 != 0 || user_style.get() != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    } else {
        UserRuns::NONE
    };
    let [brush_style, color, _] = match ctx.read_or_raise::<[u32; 3]>(Va::new(brush.0))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if brush_style != 0 {
        return Err(unsupported(API, Gdi32Case::NonSolidBrush));
    }
    // 化粧のペン: PS_NULL の他は種類 0 から 4 と 7・8 で太さは 1 のみ。幾何のペン: 破線の種類は太さ 0 で作れず、8 と 9 は無い。
    let refused = if geometric {
        matches!(kind, 8 | 9) || matches!(kind, 1..=4) && width.0 == 0
    } else if kind == PS_NULL {
        style.0 & !0xF != 0
    } else {
        !matches!(kind, 0..=4 | 7 | 8) || style.0 & !0xF != 0 || width.0 != 1
    };
    if refused {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    // PS_NULL のペンは色 0 で太さ 1。
    let (color, width) = if kind == PS_NULL { (ColorRef::new(0), 1) } else { (ColorRef::new(color), width.0.cast_unsigned()) };
    let style = if kind == PS_NULL { PS_NULL } else { style.0 };
    insert_pen(ctx, Pen { style, width, color, ext: kind != PS_NULL, user })
}

/// ペンの GetObject: LOGPEN を書く。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 出力先が NULL なら 16。大きさ 0 は ERROR_NOACCESS で 0。大きさが 16 より小さければ何も書かずに 0。他は LOGPEN の 16 バイトを書いて 16 (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Pen, u32, u32) -> Result<Reply, End>)]
pub(super) fn pen_object(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, pen: Pen, size: u32, out: u32) -> Result<Reply, End> {
    if pen.ext {
        // ExtCreatePen のペン (PS_NULL 以外): EXTLOGPEN。全体より小さい出力先は 0、足りれば書いて全体の長さ。
        let bytes = pen.extlogpen();
        let length = u32::clamped(bytes.len());
        if out == 0 {
            return Ok(Reply::Return(length));
        }
        if size < length {
            return Ok(Reply::Return(0));
        }
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(api, Gdi32Case::UnwritableOut)?;
        return Ok(Reply::Return(length));
    }
    if out == 0 {
        return Ok(Reply::Return(LOGPEN_LEN));
    }
    // 大きさ 0 の出力先は ERROR_NOACCESS (guest/objectw.golden の pen)。
    if size == 0 {
        return ctx.fail(WinError::EMPTY_PEN_ROOM, 0);
    }
    if size < LOGPEN_LEN {
        return Ok(Reply::Return(0));
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &pen.logpen()).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(LOGPEN_LEN))
}
