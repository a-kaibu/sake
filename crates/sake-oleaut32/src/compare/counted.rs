//! 文字列と数を比べる。

use sake_num::{Absent, OrAbsent};
use core::cmp::Ordering;
use sake_variant::{DATE, number};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_variant::math::compute::Operand;
use sake_variant::math::grade::Grade;
use sake_variant::math::order;
use crate::Oleaut32;
use crate::answer::{Stop, failed};
use crate::bstr;
use sake_variant::Halves;
use sake_variant::amount::{Amount, Kind};
use sake_variant::decimal::Precise;
use crate::compare::values::{Stops, default_locale, plain};
use sake_oleaut32_core::change::{Asked, Content, TEXT, TRUTH, amount, spelled};
use sake_oleaut32_core::variant::Stored;
use super::{ALPHABOOL, E_FAIL, LONG, numbering, operand, ordering, units};

/// VARIANT の片側: 数。
#[derive(Debug, Clone, Copy)]
pub(super) struct Counted {
    /// 一番上のビットを除いた種類。
    pub(super) kind: u16,
    /// VARIANT の値。
    pub(super) stored: Stored,
    /// 種類に VT_HARDTYPE が在る。
    pub(super) hard: bool,
}

/// 文字列 `string` を数 `number` の種類の値に読んだ (`dated` なら日時に読んだ)、数と文字列の順。読めなければ `None`。
///
/// # 契約
/// - 拒む: [`operand`] の拒むもの、kome の失敗なら `End`
/// - 後: 真偽の値の数は文字列を真偽の値に、`dated` なら日時 (その書き方でなければ数) に、他は数に読む。空の文字列は読めない。`&` で始まる数だけの他は、読むときに最後のエラーを 0 にする @test(sake::guests varcmphard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Counted, (u32, bool), u32) -> Result<Option<Ordering>, Stop>)]
pub(super) fn read_as(ctx: &mut Ctx<'_, '_, Oleaut32>, number: Counted, (string, dated): (u32, bool), locale: u32) -> Result<Option<Ordering>, Stop> {
    const API: &str = "VarCmp";
    if string == 0 {
        return Ok(None);
    }
    let text = units(&bstr::contents(ctx, API, string)?);
    let mut left = operand(number.kind, number.stored)?;
    let found = numbering(ctx, locale)?;
    let right = if dated {
        let Some(_) = found else { return Ok(None) };
        match plain(ctx, API, Content::Text(Some(string).filter(|at| *at != 0)), TEXT, Asked { kind: DATE, flags: 0, locale }) {
            Ok([_, _, low, high]) => Operand { grade: Grade::Date, amount: amount(Kind::Date, Halves { low, high }.joined()) },
            // 日時の書き方でない文字列は、数に読む。
            Err(Stop::Answer(_)) => match found.and_then(|lc| number::read(&text, lc).ok()).and_then(|read| Amount::Text(read).double().ok()) {
                Some(real) => Operand { grade: Grade::Date, amount: Amount::Real(real, Precise::Fifteen) },
                None => return Ok(None),
            },
            Err(end) => return Err(end),
        }
    } else {
        let fallback = default_locale(ctx);
        let lc = found.absent(Absent::Declined, fallback);
        let truth = number.kind == TRUTH;
        if !number::bare(&text, truth) {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        let spelled_truth = if truth { number::truth(&text, lc) } else { None };
        let read = match spelled_truth {
            Some(_) => None,
            None => match number::read(&text, lc).map(Amount::Text) {
                Ok(read) => match read.double() {
                    Ok(real) => Some((read, real)),
                    Err(_) => return Ok(None),
                },
                Err(_) => return Ok(None),
            },
        };
        match read {
            _ if truth => {
                let set = spelled_truth.absent(Absent::Declined, read.is_some_and(|(_, real)| real != 0.0));
                Operand { grade: Grade::Short, amount: Amount::Truth(if set { -1 } else { 0 }) }
            }
            Some((read, real)) => {
                // 単精度の数も、文字列とは倍精度で比べる。範囲の外の DECIMAL と通貨は符号の側に在るとする。
                if left.grade == Grade::Single {
                    left.grade = Grade::Double;
                }
                let fits = match left.grade {
                    Grade::Decimal => read.decimal().is_ok(),
                    Grade::Money => read.money().is_ok(),
                    Grade::Empty | Grade::Byte | Grade::Short | Grade::Long | Grade::Huge | Grade::Single | Grade::Double | Grade::Date => true,
                };
                Operand { grade: Grade::Double, amount: if fits { read } else { Amount::Real(real, Precise::Fifteen) } }
            }
            None => return Ok(None),
        }
    };
    Ok(Some(order::ordered(&left, &right).map_err(|refused| refused.stop(API))?))
}

/// 数 `number` を文字列に綴った、数と文字列の順。
///
/// # 契約
/// - 拒む: [`ordering`] の拒むもの。無い地域の日時は最後のエラーを ERROR_INVALID_PARAMETER にして E_FAIL
/// - 後: 数の綴り (真偽の値は True か False) と文字列の VarBstrCmp の順。綴った文字列を放すので、最後のエラーは 0 @test(sake::guests varcmphard::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Counted, u32, (u32, u32)) -> Result<Ordering, Stop>)]
pub(super) fn written_as(ctx: &mut Ctx<'_, '_, Oleaut32>, number: Counted, string: u32, (locale, flags): (u32, u32)) -> Result<Ordering, Stop> {
    const API: &str = "VarCmp";
    let text = bstr::contents(ctx, API, string)?;
    let lc = match numbering(ctx, locale)? {
        Some(found) => found,
        None if number.kind == DATE => {
            ctx.set_last_error(WinError::INVALID_PARAMETER)?;
            return Err(failed(E_FAIL));
        }
        None => default_locale(ctx),
    };
    let shown = operand(number.kind, number.stored)?.amount;
    let written = spelled(&shown, number.kind, Asked { kind: TEXT, flags: ALPHABOOL, locale: 0 }, lc).map_err(|refused| refused.stop(API))?;
    let written: Vec<u8> = written.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let order = ordering(ctx, API, (&written, &text), (locale, flags));
    ctx.set_last_error(WinError::SUCCESS)?;
    order
}

/// 数 `number` と文字列 `string` の順。
///
/// # 契約
/// - 拒む: [`read_as`] と [`written_as`] の拒むもの
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varcmphard::the_default_host_matches_windows) @test(sake::guests varcmp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Counted, (u32, bool), (u32, u32)) -> Result<Ordering, Stop>)]
pub(super) fn mixed(ctx: &mut Ctx<'_, '_, Oleaut32>, number: Counted, (string, hard): (u32, bool), settings: (u32, u32)) -> Result<Ordering, Stop> {
    let (locale, _) = settings;
    match (number.hard, hard) {
        (false, false) => Ok(Ordering::Less),
        (false, true) => written_as(ctx, number, string, settings),
        (true, false) => Ok(read_as(ctx, number, (string, number.kind == DATE), locale)?.absent(Absent::Windows("varcmphard"), Ordering::Less)),
        (true, true) if number.kind == DATE => Ok(read_as(ctx, number, (string, false), locale)?.absent(Absent::Windows("varcmphard"), Ordering::Less)),
        (true, _) => {
            let zero = Counted { kind: LONG, stored: Stored { kind: LONG, data: [0, 0], words: sake_variant::decimal::Words([0; 4]) }, hard: true };
            let below = read_as(ctx, zero, (string, false), locale)? == Some(Ordering::Greater);
            Ok(if below { Ordering::Greater } else { Ordering::Less })
        }
    }
}
