//! VARIANT (oleaut32 の `VariantInit`・`VariantClear`・`VariantChangeType`) と、終わりの 0 までの文字列の BSTR (`SysAllocString`)。
//!
//! Windows 実機 (guest/variant.golden) で測った決まり:
//! - VariantInit は 16 バイトを全て 0 にする。VariantClear は型だけを VT_EMPTY にし、他の欄は残す。どちらも最後のエラーを変えない。
//!   VT_BSTR の文字列を解放したときだけ、SysFreeString と同じく最後のエラーが 0 になる。
//! - VariantClear は VARIANT に入らない型 (15・24・77) を DISP_E_BADVARTYPE で断り、何も変えない。
//! - VT_BSTR への VariantChangeType は、整数を 10 進の数字に、VARIANT_BOOL を符号の付いた整数 (真は -1) に、VT_EMPTY と NULL の
//!   文字列を空の文字列にする。成功は最後のエラーを 0 にする。VT_NULL は DISP_E_TYPEMISMATCH で、何も変えない。
//! - SysAllocString(NULL) は NULL で最後のエラーを変えない。

#[cfg(kani)]
mod proofs;

use super::bstr;
use crate::end::End;
use crate::guest::Va;
use crate::text::Wide;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Oleaut32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::oleaut32::Oleaut32;

/// VARIANT と SysAllocString の関数。
pub static APIS: [Api; 4] = [
    api!(Oleaut32, "SysAllocString", sys_alloc_string),
    api!(Oleaut32, "VariantChangeType", variant_change_type),
    api!(Oleaut32, "VariantClear", variant_clear),
    api!(Oleaut32, "VariantInit", variant_init),
];

/// S_OK。
const S_OK: u32 = 0;
/// DISP_E_BADVARTYPE。
const BAD_TYPE: u32 = 0x8002_0008;
/// DISP_E_TYPEMISMATCH。
const MISMATCH: u32 = 0x8002_0005;
/// VT_EMPTY。
const EMPTY: u16 = 0;
/// VT_NULL。
const NULL: u16 = 1;
/// VT_I2。
const I2: u16 = 2;
/// VT_I4。
const I4: u16 = 3;
/// VT_BSTR。
const BSTR: u16 = 8;
/// VT_DISPATCH。
const DISPATCH: u16 = 9;
/// VT_BOOL。
const BOOL: u16 = 11;
/// VT_UNKNOWN。
const UNKNOWN: u16 = 13;
/// VT_UI1。
const UI1: u16 = 17;
/// VT_UI4。
const UI4: u16 = 19;
/// VT_I8。
const I8: u16 = 20;
/// 読む文字列の上限 (UTF-16 の単位)。
const TEXT_LIMIT: usize = 0x1_0000;

/// VARIANT の中身を手放すときにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Clearing {
    /// 何も持たない (型を VT_EMPTY にするだけ)。
    Nothing,
    /// BSTR を解放する。
    Text,
    /// VARIANT に入らない型。
    Refused,
}

/// 型 `kind` と値の語 `value` の VARIANT の手放し方。
///
/// # 契約
/// - 拒む: 測っていない型 (NULL でないオブジェクト、配列など) は `None`
/// - 後: VT_BSTR は `Text`、15・24・77 は `Refused`、数と指すだけの型 (VT_BYREF) と NULL のオブジェクトは `Nothing` @test(sake::guests variant::the_default_host_matches_windows) @kani(oleaut_variant_clearing)
///
/// 篩型で絞らない: 型と値はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16, u32) -> Option<Clearing>)]
const fn clearing(kind: u16, value: u32) -> Option<Clearing> {
    match kind {
        BSTR => Some(Clearing::Text),
        DISPATCH | UNKNOWN if value == 0 => Some(Clearing::Nothing),
        EMPTY..=7 | 10 | BOOL | 14 | 16..=23 | 0x4003 | 0x4008 => Some(Clearing::Nothing),
        15 | 24 | 77 => Some(Clearing::Refused),
        _ => None,
    }
}

/// 整数の型 `kind` の、値の二つの語が表す数。
///
/// # 契約
/// - 拒む: 測った整数の型 (VT_I2・VT_I4・VT_BOOL・VT_UI1・VT_UI4・VT_I8) でなければ `None`
/// - 後: 型の幅だけを読んだ、符号のある型なら符号の付いた数 @test(sake::guests variant::the_default_host_matches_windows) @kani(oleaut_variant_number)
///
/// 篩型で絞らない: 型と値はどの値でも (ビットを読むだけ)
#[flux_rs::spec(fn(u16, u32, u32) -> Option<i64>)]
fn number(kind: u16, low: u32, high: u32) -> Option<i64> {
    let [b0, b1, b2, b3] = low.to_le_bytes();
    let [b4, b5, b6, b7] = high.to_le_bytes();
    match kind {
        I2 | BOOL => Some(i64::from(i16::from_le_bytes([b0, b1]))),
        I4 => Some(i64::from(i32::from_le_bytes([b0, b1, b2, b3]))),
        UI1 => Some(i64::from(b0)),
        UI4 => Some(i64::from(low)),
        I8 => Some(i64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7])),
        _ => None,
    }
}

/// `text` の BSTR の文字列。
///
/// # 契約
/// - 拒む: 読めないか、上限の中に終わりの 0 の無い文字列なら `api` の `End`
/// - 後: 終わりの 0 の前までの文字列 @test(sake::guests variant::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<Wide, End>)]
fn read(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, text: u32) -> Result<Wide, End> {
    match abi::read_wide(ctx.process(), ctx.env(), Va::new(text), TEXT_LIMIT).or_fault()? {
        Ok(Some(text)) => Ok(text),
        Ok(None) | Err(_) => Err(unsupported(api, Oleaut32Case::BstrUnreadable)),
    }
}

/// # 契約
/// - 拒む: 読めないか長すぎる文字列、ヒープから取れなければ `End`
/// - 後: NULL なら NULL で最後のエラーを変えない。他は終わりの 0 の前までを写した新しい BSTR で、最後のエラーは 0 @test(sake::guests variant::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32,)) -> Result<Reply, End>)]
fn sys_alloc_string(ctx: &mut Ctx<'_, '_, Oleaut32>, (text,): (u32,)) -> Result<Reply, End> {
    const API: &str = "SysAllocString";
    if text == 0 {
        return Ok(Reply::Return(0));
    }
    let text = read(ctx, API, text)?;
    let string = bstr::string(ctx, API, &text)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(string))
}

/// # 契約
/// - 拒む: 書けなければ access violation
/// - 後: 16 バイトを全て 0 にする。最後のエラーは変えない @test(sake::guests variant::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn variant_init(ctx: &mut Ctx<'_, '_, Oleaut32>, (variant,): (Va,)) -> Result<Reply, End> {
    Ok(ctx.write_or_raise(variant, &[0; 16])?.err().unwrap_or(Reply::Return(0)))
}

/// VARIANT `variant` の型と、値の二つの語。読めなければ access violation の答え。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 先頭の 16 ビットの型と、8 バイト目からの二つの語 @test(sake::guests variant::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Va) -> Result<Result<(u16, u32, u32), Reply>, End>)]
fn fields(ctx: &mut Ctx<'_, '_, Oleaut32>, variant: Va) -> Result<Result<(u16, u32, u32), Reply>, End> {
    Ok(ctx.read_or_raise::<[u8; 16]>(variant)?.map(|[k0, k1, _, _, _, _, _, _, v0, v1, v2, v3, v4, v5, v6, v7]| {
        (u16::from_le_bytes([k0, k1]), u32::from_le_bytes([v0, v1, v2, v3]), u32::from_le_bytes([v4, v5, v6, v7]))
    }))
}

/// # 契約
/// - 拒む: 測っていない型 ([`clearing`])、BSTR でない VT_BSTR の値なら `End`。読み書きできなければ access violation
/// - 後: VT_BSTR なら文字列を解放して最後のエラーを 0 にし (NULL なら変えない)、型を VT_EMPTY にして S_OK。他の欄は残す。VARIANT に入らない型は何も変えずに DISP_E_BADVARTYPE @test(sake::guests variant::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を解放した後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va,)) -> Result<Reply, End>)]
fn variant_clear(ctx: &mut Ctx<'_, '_, Oleaut32>, (variant,): (Va,)) -> Result<Reply, End> {
    const API: &str = "VariantClear";
    let (kind, value, _) = match fields(ctx, variant)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    match clearing(kind, value).ok_or(unsupported(API, Oleaut32Case::VariantType))? {
        Clearing::Refused => return Ok(Reply::Return(BAD_TYPE)),
        Clearing::Text => bstr::discard(ctx, API, value)?,
        Clearing::Nothing => {}
    }
    Ok(ctx.write_or_raise(variant, &EMPTY.to_le_bytes())?.err().unwrap_or(Reply::Return(S_OK)))
}

/// # 契約
/// - 拒む: 違う VARIANT への直し、0 でない旗、VT_BSTR でない行き先の型、測っていない元の型 ([`number`])、読めない文字列なら `End`。読み書きできなければ access violation
/// - 後: 中身を文字列に直した新しい BSTR を VT_BSTR で置き (元の文字列は解放する)、最後のエラーを 0 にして S_OK。VT_NULL は何も変えずに DISP_E_TYPEMISMATCH @test(sake::guests variant::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, u32, u32)) -> Result<Reply, End>)]
fn variant_change_type(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from, flags, wanted): (Va, Va, u32, u32)) -> Result<Reply, End> {
    const API: &str = "VariantChangeType";
    // 旗と型は 16 ビットの引数で、語の上の半分は決まっていない。
    if to != from || flags & 0xFFFF != 0 || wanted & 0xFFFF != u32::from(BSTR) {
        return Err(unsupported(API, Oleaut32Case::VariantChange));
    }
    let (kind, low, high) = match fields(ctx, from)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    let text = match kind {
        NULL => return Ok(Reply::Return(MISMATCH)),
        BSTR if low != 0 => read(ctx, API, low)?,
        EMPTY | BSTR => Wide::default(),
        _ => {
            let number = number(kind, low, high).ok_or(unsupported(API, Oleaut32Case::VariantType))?;
            Wide::new(number.to_string().encode_utf16().collect())
        }
    };
    let string = bstr::string(ctx, API, &text)?;
    if kind == BSTR {
        bstr::discard(ctx, API, low)?;
    }
    for (at, bytes) in [(from.get(), BSTR.to_le_bytes().to_vec()), (from.get().wrapping_add(8), string.to_le_bytes().to_vec())] {
        if let Err(reply) = ctx.write_or_raise(Va::new(at), &bytes)? {
            return Ok(reply);
        }
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(S_OK))
}
