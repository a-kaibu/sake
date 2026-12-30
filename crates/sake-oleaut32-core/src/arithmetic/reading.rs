//! 演算の相手の読み方。

use sake_variant::Halves;
use sake_variant::amount::{Amount, Kind, Whole};
use sake_variant::decimal::Decimal;
use sake_variant::math::compute::Operand;
use sake_variant::math::grade::Grade;
use sake_variant::number;
use sake_winapi::args::LocaleNumber;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::bstr::shared::contents;
use crate::cases::Oleaut32Case;
use crate::change::{DISPATCH, EMPTY, ERROR, NULL, TEXT, amount};
use crate::kind::{ARRAY, DISP_E_BADVARTYPE, DISP_E_TYPEMISMATCH, held};
use crate::safearray::Fail;
use crate::variant::{Speaking, Stored, locale, refused};

/// VT_RECORD。
const RECORD: u16 = 0x24;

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

/// VARIANT `value` の、計算の元の値。VT_ERROR・VT_RECORD・配列は `Never`。
pub(super) fn given(value: Stored) -> Result<Given, Fail> {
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
            let found = Kind::of(kind).ok_or(Fail::Code(DISP_E_BADVARTYPE))?;
            let grade = Grade::of(found).ok_or(Fail::Code(DISP_E_BADVARTYPE))?;
            let amount = if found == Kind::Decimal {
                Amount::Decimal(Decimal::read(value.words).ok_or_else(|| refused(sake_variant::Refused::Invalid))?)
            } else {
                amount(found, Halves { low, high }.joined())
            };
            Given::Ready(Operand { grade, amount })
        }
    })
}

/// 番地 `string` の BSTR を読んだ数。`truths` なら真偽の値の綴りも読む。`&` で始まる数でなければ、最後のエラーを 0 にする。
pub(super) fn text(speaking: &mut Speaking<'_>, string: u32, truths: bool) -> Result<Operand, Fail> {
    if string == 0 {
        return Err(Fail::Code(DISP_E_TYPEMISMATCH));
    }
    let bytes = contents(speaking.machine, Va::new(string))?;
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    if !number::bare(&units, false) {
        speaking.machine.keep_error(WinError::SUCCESS)?;
    }
    let locale = locale(speaking.default, LocaleNumber(0))?;
    if truths && let Some(truth) = number::truth(&units, locale) {
        return Ok(Operand { grade: Grade::Short, amount: Amount::Truth(if truth { -1 } else { 0 }) });
    }
    let amount = Amount::Text(number::read(&units, locale).map_err(refused)?);
    amount.double().map_err(refused)?;
    Ok(Operand { grade: Grade::Double, amount })
}

/// 和・差・積・商の元の値を、計算できる値にする。VT_NULL なら `None`。もう一方が VT_NULL (`null`) なら、NULL のオブジェクトも VT_NULL として扱う。
pub(super) fn operand(speaking: &mut Speaking<'_>, given: Given, null: bool) -> Result<Option<Operand>, Fail> {
    match given {
        Given::Null => Ok(None),
        Given::Ready(operand) => Ok(Some(operand)),
        Given::Text(string) => text(speaking, string, false).map(Some),
        Given::Object(0) if null => Ok(None),
        Given::Object(0) | Given::Never => Err(Fail::Code(DISP_E_TYPEMISMATCH)),
        Given::Object(_) => Err(Fail::Halt(Halt::Refused(Oleaut32Case::DefaultProperty.into()))),
    }
}
