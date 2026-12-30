//! 演算の相手の読み方。

use sake::win::api::unsupported;
use sake_oleaut32_core::cases::Oleaut32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Oleaut32;
use crate::answer::{DISP_E_BADVARTYPE, DISP_E_TYPEMISMATCH, Stop, failed};
use crate::bstr;
use sake_oleaut32_core::kind::{ARRAY, held};
use sake_variant::Halves;
use sake_variant::amount::{Amount, Kind, Whole};
use sake_variant::decimal::Decimal;
use crate::variant::change::{DISPATCH, EMPTY, ERROR, NULL, Refused, Stops, Stored, TEXT, amount, locale, number};
use super::compute::Operand;
use super::grade::Grade;
use super::made::Made;
use super::RECORD;

/// 計算の元の値。
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Given {
    /// VT_NULL。
    Null,
    /// 数か VT_EMPTY。
    Ready(Operand),
    /// BSTR の番地。
    Text(u32),
    /// IDispatch の番地。
    Object(u32),
    /// 値にならない種類。
    Never,
}

/// 番地 `at` の VARIANT `value` の、計算の元の値。
///
/// # 契約
/// - 拒む: 計算できない種類は DISP_E_BADVARTYPE、欄の正しくない DECIMAL は E_INVALIDARG
/// - 後: VT_ERROR・VT_RECORD・配列は `Never` @test(sake::guests varkinds::the_default_host_matches_windows)
pub(super) fn given(api: &'static str, value: Stored) -> Result<Given, Stop> {
    let kind = value.kind;
    let [low, high] = value.data;
    Ok(match kind {
        EMPTY => Given::Ready(Operand { grade: Grade::Empty, amount: Amount::Whole(Whole::Long, 0) }),
        NULL => Given::Null,
        TEXT => Given::Text(low),
        DISPATCH => Given::Object(low),
        ERROR | RECORD => Given::Never,
        _ if kind & ARRAY != 0 && held(kind).is_some() => Given::Never,
        _ => {
            let found = Kind::of(kind).ok_or(failed(DISP_E_BADVARTYPE))?;
            let grade = Grade::of(found).ok_or(failed(DISP_E_BADVARTYPE))?;
            let amount = if found == Kind::Decimal {
                Amount::Decimal(Decimal::read(value.words).ok_or_else(|| Refused::Invalid.stop(api))?)
            } else {
                amount(found, Halves { low, high }.joined())
            };
            Given::Ready(Operand { grade, amount })
        }
    })
}

/// 番地 `string` の BSTR を読んだ数。`truths` なら真偽の値の綴りも読む。
///
/// # 契約
/// - 拒む: NULL と読めない文字列は DISP_E_TYPEMISMATCH、倍精度の数に入らなければ DISP_E_OVERFLOW。kome の失敗なら `End`
/// - 後: `&` で始まる数でなければ、最後のエラーを 0 にする @test(sake::guests varkinds::the_default_host_matches_windows) @test(sake::guests varspot::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, bool) -> Result<Operand, Stop>)]
pub(super) fn text(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32, truths: bool) -> Result<Operand, Stop> {
    if string == 0 {
        return Err(failed(DISP_E_TYPEMISMATCH));
    }
    let contents = bstr::contents(ctx, api, string)?;
    let units: Vec<u16> = contents.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    if !number::bare(&units, false) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let locale = locale(ctx, api, 0)?;
    if truths && let Some(truth) = number::truth(&units, locale) {
        return Ok(Operand { grade: Grade::Short, amount: Amount::Truth(if truth { -1 } else { 0 }) });
    }
    let amount = Amount::Text(number::read(&units, locale).map_err(|refused| refused.stop(api))?);
    amount.double().map_err(|refused| refused.stop(api))?;
    Ok(Operand { grade: Grade::Double, amount })
}

/// 和・差・積・商の元の値を、計算できる値にする。VT_NULL なら `None`。
///
/// # 契約
/// - 拒む: [`text`] の拒むもの、値にならない種類と NULL のオブジェクトは DISP_E_TYPEMISMATCH。NULL でないオブジェクトは `Unsupported`
/// - 後: もう一方が VT_NULL (`null`) なら、NULL のオブジェクトも VT_NULL として扱う @test(sake::guests varspot::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Given, bool) -> Result<Option<Operand>, Stop>)]
pub(super) fn operand(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, given: Given, null: bool) -> Result<Option<Operand>, Stop> {
    match given {
        Given::Null => Ok(None),
        Given::Ready(operand) => Ok(Some(operand)),
        Given::Text(string) => text(ctx, api, string, false).map(Some),
        Given::Object(0) if null => Ok(None),
        Given::Object(0) | Given::Never => Err(failed(DISP_E_TYPEMISMATCH)),
        Given::Object(_) => Err(unsupported(api, Oleaut32Case::DefaultProperty).into()),
    }
}

/// VT_NULL の答え。
///
/// # 契約
/// - 後: 種類の語だけを書く @test(sake::guests varspot::the_default_host_matches_windows)
pub(super) fn null() -> Made {
    Made::value(NULL, &[])
}
