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

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Oleaut32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::oleaut32::Oleaut32;
use crate::win::oleaut32::answer::{DISP_E_BADVARTYPE, DISP_E_TYPEMISMATCH, Stop, after, failed, put, settled};
use crate::win::oleaut32::bstr;

use super::super::kind::{ARRAY, held};
use super::amount::{Amount, Kind, Whole};
use super::decimal::Decimal;
use super::{Asked, Content, DATA, DISPATCH, EMPTY, ERROR, NULL, Refused, Stops, Stored, TEXT, UNKNOWN, amount, locale, number, plain, reached};


use sake_variant::math::{compute, grade, made};
use self::compute::{Operand, computed, divided, negated};
use self::grade::{Grade, Sum};
use self::made::Made;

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

/// 計算の元の値。
#[derive(Debug, Clone, PartialEq)]
enum Given {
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
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&str, Stored) -> Result<Given, Stop>)]
fn given(api: &'static str, value: Stored) -> Result<Given, Stop> {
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
                amount(found, u64::from(high) << 32 | u64::from(low))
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, bool) -> Result<Operand, Stop>)]
fn text(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32, truths: bool) -> Result<Operand, Stop> {
    if string == 0 {
        return Err(failed(DISP_E_TYPEMISMATCH));
    }
    let contents = bstr::contents(ctx, api, string)?;
    let units: Vec<u16> = contents.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    if !number::bare(&units, false) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    let locale = locale(ctx, api, Asked { kind: TEXT, flags: 0, locale: 0 })?;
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Given, bool) -> Result<Option<Operand>, Stop>)]
fn operand(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, given: Given, null: bool) -> Result<Option<Operand>, Stop> {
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
#[flux_rs::spec(fn() -> Made)]
fn null() -> Made {
    Made::value(NULL, &[])
}

/// 和・差・積・商。
///
/// # 契約
/// - 拒む: 規則はこのファイルの先頭。kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varkinds::the_default_host_matches_windows) @test(sake::guests varspot::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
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
        (read.grade, super::number_words(&read.amount, width).map_err(|refused| refused.stop(api))?)
    } else {
        let grade = if value.kind == EMPTY { Some(Grade::Empty) } else { Kind::of(value.kind).and_then(Grade::of) };
        let (kind, content): (u16, Content) = reached(ctx, api, value, at)?;
        (grade.unwrap_or(Grade::Long), plain(ctx, api, content, kind, Asked { kind: width, flags: 0, locale: 0 })?)
    };
    let [_, _, low, high] = words;
    Ok(Some((grade, if width == HUGE { (u64::from(high) << 32 | u64::from(low)).cast_signed() } else { i64::from(low.cast_signed()) })))
}

/// 整数の商と余り。
///
/// # 契約
/// - 拒む: 規則はこのファイルの先頭。kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varidiv::the_default_host_matches_windows) @test(sake::guests varmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Sum, (Stored, u32), (Stored, u32)) -> Result<Made, Stop>)]
fn quotient(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, sum: Sum, left: (Stored, u32), right: (Stored, u32)) -> Result<Made, Stop> {
    let width = if left.0.kind == HUGE || right.0.kind == HUGE { HUGE } else { LONG };
    let first = integer(ctx, api, left.0, left.1, width)?;
    let second = integer(ctx, api, right.0, right.1, width)?;
    let (Some((left, first)), Some((right, second))) = (first, second) else {
        return Ok(null());
    };
    divided(sum, left.with(sum, right), first, second).map_err(|refused| refused.stop(api))
}

/// 答え `made` を番地 `to` の VARIANT へ書いた HRESULT。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 前に入っていた値は放さず、失敗なら種類の語を 0 にする @test(sake::guests varspot::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリに書くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Sum, (u32, u32, u32)) -> Result<Reply, End>)]
fn paired(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, sum: Sum, (left, right, to): (u32, u32, u32)) -> Result<Reply, End> {
    let mut made = || {
        let (first, second) = (Stored::read(ctx, left)?, Stored::read(ctx, right)?);
        match sum {
            Sum::Add | Sum::Subtract | Sum::Multiply | Sum::Divide => arithmetic(ctx, api, sum, first, second),
            Sum::Whole | Sum::Rest => quotient(ctx, api, sum, (first, left), (second, right)),
        }
    };
    let made = made();
    placed(ctx, to, made)
}

/// 番地 `at` の VARIANT の符号を返した答え。
///
/// # 契約
/// - 拒む: 計算できない種類は DISP_E_BADVARTYPE、値にならない種類は DISP_E_TYPEMISMATCH。kome の失敗なら `End`
/// - 後: 規則は [`negated`]。VT_ERROR と VT_UNKNOWN の失敗だけは、答えの置き場所に触れない @test(sake::guests varkinds::the_default_host_matches_windows) @test(sake::guests varspot::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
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
    let bits = if value.kind == TEXT { operand.amount.double().map_err(|refused| refused.stop(api))?.to_bits() } else { u64::from(high) << 32 | u64::from(low) };
    negated(&operand, bits).map_err(|refused| refused.stop(api))
}

/// `VarAdd(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 和。規則はこのファイルの先頭 @test(sake::guests varadd::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn var_add(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (u32, u32, u32)) -> Result<Reply, End> {
    paired(ctx, "VarAdd", Sum::Add, places)
}

/// `VarDiv(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 商。規則はこのファイルの先頭 @test(sake::guests vardiv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn var_div(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (u32, u32, u32)) -> Result<Reply, End> {
    paired(ctx, "VarDiv", Sum::Divide, places)
}

/// `VarIdiv(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 整数の商。規則はこのファイルの先頭 @test(sake::guests varidiv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn var_idiv(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (u32, u32, u32)) -> Result<Reply, End> {
    paired(ctx, "VarIdiv", Sum::Whole, places)
}

/// `VarMod(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 整数の商の余り。規則はこのファイルの先頭 @test(sake::guests varmod::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn var_mod(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (u32, u32, u32)) -> Result<Reply, End> {
    paired(ctx, "VarMod", Sum::Rest, places)
}

/// `VarMul(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 積。規則はこのファイルの先頭 @test(sake::guests varmul::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn var_mul(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (u32, u32, u32)) -> Result<Reply, End> {
    paired(ctx, "VarMul", Sum::Multiply, places)
}

/// `VarSub(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 差。規則はこのファイルの先頭 @test(sake::guests varsub::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn var_sub(ctx: &mut Ctx<'_, '_, Oleaut32>, places: (u32, u32, u32)) -> Result<Reply, End> {
    paired(ctx, "VarSub", Sum::Subtract, places)
}

/// `VarNeg(値, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`opposite`] @test(sake::guests varkinds::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32)) -> Result<Reply, End>)]
fn var_neg(ctx: &mut Ctx<'_, '_, Oleaut32>, (value, to): (u32, u32)) -> Result<Reply, End> {
    let made = opposite(ctx, value);
    placed(ctx, to, made)
}
