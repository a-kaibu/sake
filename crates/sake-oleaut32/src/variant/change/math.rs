//! VARIANT の計算 (oleaut32 の `VarAdd`・`VarSub`・`VarMul`・`VarDiv`・`VarIdiv`・`VarMod`・`VarNeg`)。
//!
//! 全て Windows 実機 (guest/varadd.golden・varsub.golden・varmul.golden・vardiv.golden・varidiv.golden・varmod.golden・vardecs.golden・varkinds.golden・varspot.golden) で測った。
//! - 計算の種類は [`grade::Grade::with`]、答えの種類と値は [`compute`]、答えの置き場所に書くバイトは [`made`]。
//! - 和・差・積・商は、数か文字列か VT_EMPTY か VT_NULL の値だけを受け取る。計算できない種類がどちらかに在れば、値を見ずに DISP_E_BADVARTYPE。
//!   VT_ERROR・配列・レコードは DISP_E_TYPEMISMATCH で、差・積・商では左の値の文字列を読んだ後に断る。
//! - どちらかが VT_NULL なら VT_NULL。ただし差・積・商と整数の商と余りは、先に両方の値を読む。
//! - 和は、VT_EMPTY とならもう一方の写し、文字列どうしなら繋いだ文字列。差は、右が VT_EMPTY なら左の写し。
//! - 整数の商と余りは、左から順に [`VariantChangeType`](super::APIS) と同じに VT_I4 (どちらかが VT_I8 なら VT_I8) へ変える。文字列は真偽の値の綴りも読む。
//! - 文字列を読むか作れば最後のエラーを 0 にする。`&` で始まる数だけを読むなら変えない。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::Oleaut32;
use crate::answer::{DISP_E_BADVARTYPE, DISP_E_TYPEMISMATCH, Stop, after, failed, put, settled};
use crate::bstr;

use sake_oleaut32_core::kind::held;
use sake_variant::Halves;
use sake_variant::amount::{Amount, Kind};
use sake_oleaut32_core::change::number_words;
use super::{Asked, Content, DATA, EMPTY, ERROR, NULL, Stops, Stored, TEXT, UNKNOWN, plain, reached};


use sake_variant::math::{compute, grade, made};
use self::compute::{Division, computed, divided, negated};
use self::grade::{Grade, Sum};
use self::made::Made;

mod reading;
use reading::{Given, given, text, operand, null};

mod api;
use api::{var_add, var_div, var_idiv, var_mod, var_mul, var_sub, var_neg};

/// VARIANT の計算の関数。
pub static APIS: [Api; 7] = [
    api!(Oleaut32, "VarAdd", var_add),
    api!(Oleaut32, "VarDiv", var_div),
    api!(Oleaut32, "VarIdiv", var_idiv),
    api!(Oleaut32, "VarMod", var_mod),
    api!(Oleaut32, "VarMul", var_mul),
    api!(Oleaut32, "VarNeg", var_neg),
    api!(Oleaut32, "VarSub", var_sub),
];

/// VT_RECORD。
const RECORD: u16 = 0x24;
/// VT_I4。
const LONG: u16 = 3;
/// VT_I8。
const HUGE: u16 = 0x14;

/// 和・差・積・商。
///
/// # 契約
/// - 拒む: 規則はこのファイルの先頭。kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varkinds::the_default_host_matches_windows) @test(sake::guests varspot::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Sum, Stored, Stored) -> Result<Made, Stop>)]
fn arithmetic(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, sum: Sum, left: Stored, right: Stored) -> Result<Made, Stop> {
    let (first, second) = (given(api, left)?, given(api, right)?);
    if sum == Sum::Add {
        if first == Given::Never || second == Given::Never {
            return Err(failed(DISP_E_TYPEMISMATCH));
        }
        if first == Given::Null || second == Given::Null {
            return Ok(null());
        }
        if let Some(made) = joined(ctx, api, (left, &first), (right, &second))? {
            return Ok(made);
        }
    }
    let (left_null, right_null) = (first == Given::Null, second == Given::Null);
    let text = matches!(first, Given::Text(_));
    let first = if sum == Sum::Add && matches!(second, Given::Object(_)) { None } else { operand(ctx, api, first, right_null)? };
    let second = operand(ctx, api, second, left_null)?;
    let (Some(first), Some(second)) = (first, second) else {
        return Ok(null());
    };
    if sum == Sum::Subtract && second.grade == Grade::Empty && first.grade != Grade::Empty && !matches!(first.amount, Amount::Truth(_)) {
        if !text {
            return Ok(Made::whole(left.words));
        }
        let made = computed(sum, &first, &second).map_err(|refused| refused.stop(api))?;
        return Ok(Made { head: [made.head, vec![0; 6]].concat(), ..made });
    }
    computed(sum, &first, &second).map_err(|refused| refused.stop(api))
}

/// 値を計算しない和: VT_EMPTY とならもう一方の写し、文字列どうしなら繋いだ文字列。
///
/// # 契約
/// - 拒む: 文字列を取れなければ E_OUTOFMEMORY、kome の失敗なら `End`
/// - 後: 計算の要る組は `None`。真偽の値は写さない (VT_I2 にする) @test(sake::guests varadd::the_default_host_matches_windows) @test(sake::guests varspot::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, (Stored, &Given), (Stored, &Given)) -> Result<Option<Made>, Stop>)]
fn joined(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, left: (Stored, &Given), right: (Stored, &Given)) -> Result<Option<Made>, Stop> {
    let empty = |given: &Given| matches!(given, Given::Ready(operand) if operand.grade == Grade::Empty);
    let (value, other) = if empty(left.1) { (right, 0) } else { (left, if let Given::Text(string) = right.1 { *string } else { 0 }) };
    if !empty(left.1) && !empty(right.1) && !matches!((left.1, right.1), (Given::Text(_), Given::Text(_))) {
        return Ok(None);
    }
    match value.1 {
        Given::Text(string) => {
            ctx.set_last_error(WinError::SUCCESS)?;
            let mut contents = bstr::contents(ctx, api, *string)?;
            contents.extend(bstr::contents(ctx, api, other)?);
            let made = bstr::made(ctx, api, contents)?;
            Ok(Some(Made::value(TEXT, &made.to_le_bytes())))
        }
        Given::Ready(operand) if operand.grade != Grade::Empty && !matches!(operand.amount, Amount::Truth(_)) => Ok(Some(Made::whole(value.0.words))),
        Given::Ready(_) | Given::Null | Given::Object(_) | Given::Never => Ok(None),
    }
}

/// 整数の商か余りの元の値 (番地 `at` の `value`) の、(種類, 整数)。VT_NULL なら `None`。
///
/// # 契約
/// - 拒む: [`text`] と [`plain`] の拒むもの、VARIANT の種類でなければ DISP_E_BADVARTYPE。kome の失敗なら `End`
/// - 後: 種類 `width` (VT_I4 か VT_I8) へ変えた値 @test(sake::guests varidiv::the_default_host_matches_windows) @test(sake::guests varkinds::the_default_host_matches_windows) @test(sake::guests varspot::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Stored, u32, u16) -> Result<Option<(Grade, i64)>, Stop>)]
fn integer(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, value: Stored, at: u32, width: u16) -> Result<Option<(Grade, i64)>, Stop> {
    if held(value.kind).is_none() {
        return Err(failed(DISP_E_BADVARTYPE));
    }
    if value.kind == NULL {
        return Ok(None);
    }
    let (grade, words) = if value.kind == TEXT {
        let [string, _] = value.data;
        let read = text(ctx, api, string, true)?;
        (read.grade, number_words(&read.amount, width).map_err(|refused| refused.stop(api))?)
    } else {
        let grade = if value.kind == EMPTY { Some(Grade::Empty) } else { Kind::of(value.kind).and_then(Grade::of) };
        let (kind, content): (u16, Content<u32>) = reached(ctx, api, value, at)?;
        (grade.absent(Absent::NotFound, Grade::Long), plain(ctx, api, content, kind, Asked { kind: width, flags: 0, locale: 0 })?)
    };
    let [_, _, low, high] = words;
    Ok(Some((grade, if width == HUGE { Halves { low, high }.joined().cast_signed() } else { i64::from(low.cast_signed()) })))
}

/// 整数の商と余り。
///
/// # 契約
/// - 拒む: 規則はこのファイルの先頭。kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varidiv::the_default_host_matches_windows) @test(sake::guests varmod::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Sum, (Stored, u32), (Stored, u32)) -> Result<Made, Stop>)]
fn quotient(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, sum: Sum, left: (Stored, u32), right: (Stored, u32)) -> Result<Made, Stop> {
    let width = if left.0.kind == HUGE || right.0.kind == HUGE { HUGE } else { LONG };
    let first = integer(ctx, api, left.0, left.1, width)?;
    let second = integer(ctx, api, right.0, right.1, width)?;
    let (Some((left, first)), Some((right, second))) = (first, second) else {
        return Ok(null());
    };
    divided(sum, left.with(sum, right), Division { left: first, right: second }).map_err(|refused| refused.stop(api))
}

/// 答え `made` を番地 `to` の VARIANT へ書いた HRESULT。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 前に入っていた値は放さず、失敗なら種類の語を 0 にする @test(sake::guests varspot::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, Result<Made, Stop>) -> Result<Reply, End>)]
fn placed(ctx: &mut Ctx<'_, '_, Oleaut32>, to: u32, made: Result<Made, Stop>) -> Result<Reply, End> {
    let made = match made {
        Err(Stop::Answer(Reply::Return(answer))) => Ok(Made::failure(answer, &[])),
        made => made,
    };
    settled(made.and_then(|made| {
        put(ctx, after(to, DATA), &made.data)?;
        put(ctx, Va::new(to), &made.head)?;
        Ok(made.answer)
    }))
}

/// 二つの値の計算 `sum` をする関数の本体。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varspot::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Sum, (Va, Va, Va)) -> Result<Reply, End>)]
fn paired(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, sum: Sum, (left, right, to): (Va, Va, Va)) -> Result<Reply, End> {
    let mut made = || {
        let (first, second) = (Stored::read(ctx, left.get())?, Stored::read(ctx, right.get())?);
        match sum {
            Sum::Add | Sum::Subtract | Sum::Multiply | Sum::Divide => arithmetic(ctx, api, sum, first, second),
            Sum::Whole | Sum::Rest => quotient(ctx, api, sum, (first, left.get()), (second, right.get())),
        }
    };
    let made = made();
    placed(ctx, to.get(), made)
}

/// 番地 `at` の VARIANT の符号を返した答え。
///
/// # 契約
/// - 拒む: 計算できない種類は DISP_E_BADVARTYPE、値にならない種類は DISP_E_TYPEMISMATCH。kome の失敗なら `End`
/// - 後: 規則は [`negated`]。VT_ERROR と VT_UNKNOWN の失敗だけは、答えの置き場所に触れない @test(sake::guests varkinds::the_default_host_matches_windows) @test(sake::guests varspot::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Made, Stop>)]
fn opposite(ctx: &mut Ctx<'_, '_, Oleaut32>, at: u32) -> Result<Made, Stop> {
    let api = "VarNeg";
    let value = Stored::read(ctx, at)?;
    if matches!(value.kind, ERROR | UNKNOWN) {
        return Ok(Made { head: Vec::new(), ..Made::failure(DISP_E_TYPEMISMATCH, &[]) });
    }
    let given = given(api, value)?;
    let Some(operand) = operand(ctx, api, given, false)? else {
        return Ok(null());
    };
    let [low, high] = value.data;
    let bits = if value.kind == TEXT { operand.amount.double().map_err(|refused| refused.stop(api))?.to_bits() } else { Halves { low, high }.joined() };
    negated(&operand, bits).map_err(|refused| refused.stop(api))
}
