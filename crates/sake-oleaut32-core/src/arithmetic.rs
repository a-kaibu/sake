//! VARIANT の計算 (oleaut32 の `VarAdd`・`VarSub`・`VarMul`・`VarDiv`・`VarIdiv`・`VarMod`・`VarNeg`)。
//!
//! 全て Windows 実機 (guest/varadd.golden・varsub.golden・varmul.golden・vardiv.golden・varidiv.golden・varmod.golden・vardecs.golden・varkinds.golden・varspot.golden) で測った。
//! - 計算の種類は [`grade::Grade::with`]、答えの種類と値は [`compute`]、答えの置き場所に書くバイトは [`made`]。
//! - 和・差・積・商は、数か文字列か VT_EMPTY か VT_NULL の値だけを受け取る。計算できない種類がどちらかに在れば、値を見ずに DISP_E_BADVARTYPE。
//!   VT_ERROR・配列・レコードは DISP_E_TYPEMISMATCH で、差・積・商では左の値の文字列を読んだ後に断る。
//! - どちらかが VT_NULL なら VT_NULL。ただし差・積・商と整数の商と余りは、先に両方の値を読む。
//! - 和は、VT_EMPTY とならもう一方の写し、文字列どうしなら繋いだ文字列。差は、右が VT_EMPTY なら左の写し。
//! - 整数の商と余りは、左から順に VariantChangeType と同じに VT_I4 (どちらかが VT_I8 なら VT_I8) へ変える。文字列は真偽の値の綴りも読む。
//! - 文字列を読むか作れば最後のエラーを 0 にする。`&` で始まる数だけを読むなら変えない。

use sake_num::{Absent, OrAbsent};
use sake_variant::Halves;
use sake_variant::amount::{Amount, Kind};
use sake_variant::math::compute::{Division, computed, divided, negated, wide_quotient};
use sake_variant::math::grade::{Grade, Sum};
use sake_variant::math::made::Made;
use sake_winapi::error::WinError;
use sake_winapi::portable::VariantAt;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::bstr::shared::{contents, made};
use crate::change::{Asked, Content, EMPTY, ERROR, NULL, TEXT, UNKNOWN, number_words};
use crate::kind::{DISP_E_BADVARTYPE, DISP_E_TYPEMISMATCH, held};
use crate::safearray::make::guest;
use crate::safearray::{Fail, settled};
use crate::variant::{DATA, Speaking, Stored, plain, reached, refused};

mod reading;
use reading::{Given, given, operand, text};

#[cfg(test)]
mod tests;

/// VT_I4。
const LONG: u16 = 3;
/// VT_I8。
const HUGE: u16 = 0x14;

/// VT_NULL の答え。
fn null() -> Made {
    Made::value(NULL, &[])
}

/// 和・差・積・商。
fn arithmetic(speaking: &mut Speaking<'_>, sum: Sum, (left, right, word): (Stored, Stored, Word)) -> Result<Made, Fail> {
    let (first, second) = (given(left)?, given(right)?);
    if sum == Sum::Add {
        if first == Given::Never || second == Given::Never {
            return Err(Fail::Code(DISP_E_TYPEMISMATCH));
        }
        if first == Given::Null || second == Given::Null {
            return Ok(null());
        }
        if let Some(made) = joined(speaking, (left, &first), (right, &second), word)? {
            return Ok(made);
        }
    }
    let (left_null, right_null) = (first == Given::Null, second == Given::Null);
    let text = matches!(first, Given::Text(_));
    let first = if sum == Sum::Add && matches!(second, Given::Object(_)) { None } else { operand(speaking, first, right_null)? };
    let second = operand(speaking, second, left_null)?;
    let (Some(first), Some(second)) = (first, second) else {
        return Ok(null());
    };
    if sum == Sum::Subtract && second.grade == Grade::Empty && first.grade != Grade::Empty && !matches!(first.amount, Amount::Truth(_)) {
        if !text {
            return Ok(Made::whole(left.words));
        }
        let made = computed(sum, &first, &second).map_err(refused)?;
        return Ok(Made { head: [made.head, vec![0; 6]].concat(), ..made });
    }
    computed(sum, &first, &second).map_err(|reason| {
        refused(if sum == Sum::Divide && word == Word::Wide { wide_quotient(reason, &first, &second) } else { reason })
    })
}

/// 値を計算しない和: VT_EMPTY とならもう一方の写し、文字列どうしなら繋いだ文字列。計算の要る組は `None`。真偽の値は写さない (VT_I2 にする)。
fn joined(speaking: &mut Speaking<'_>, left: (Stored, &Given), right: (Stored, &Given), word: Word) -> Result<Option<Made>, Fail> {
    let empty = |given: &Given| matches!(given, Given::Ready(operand) if operand.grade == Grade::Empty);
    let (value, other) = if empty(left.1) { (right, 0) } else { (left, if let Given::Text(string) = right.1 { *string } else { 0 }) };
    if !empty(left.1) && !empty(right.1) && !matches!((left.1, right.1), (Given::Text(_), Given::Text(_))) {
        return Ok(None);
    }
    match value.1 {
        Given::Text(string) => {
            speaking.machine.keep_error(WinError::SUCCESS)?;
            let mut bytes = contents(speaking.machine, Va::new(*string))?;
            bytes.extend(contents(speaking.machine, Va::new(other))?);
            let string = made(speaking.machine, &bytes)?;
            Ok(Some(Made::value(TEXT, &word.address(string))))
        }
        Given::Ready(operand) if operand.grade != Grade::Empty && !matches!(operand.amount, Amount::Truth(_)) => Ok(Some(Made::whole(value.0.words))),
        Given::Ready(_) | Given::Null | Given::Object(_) | Given::Never => Ok(None),
    }
}

/// 整数の商か余りの元の値 (番地 `at` の `value`) を `width` (VT_I4 か VT_I8) にした (種類, 整数)。VT_NULL なら `None`。
fn integer(speaking: &mut Speaking<'_>, value: Stored, at: Va, width: u16) -> Result<Option<(Grade, i64)>, Fail> {
    if held(value.kind).is_none() {
        return Err(Fail::Code(DISP_E_BADVARTYPE));
    }
    if value.kind == NULL {
        return Ok(None);
    }
    let (grade, words) = if value.kind == TEXT {
        let [string, _] = value.data;
        let read = text(speaking, string, true)?;
        (read.grade, number_words(&read.amount, width).map_err(refused)?)
    } else {
        let grade = if value.kind == EMPTY { Some(Grade::Empty) } else { Kind::of(value.kind).and_then(Grade::of) };
        let (kind, content): (u16, Content<u32>) = reached(&mut guest(speaking.machine), value, at)?;
        (grade.absent(Absent::NotFound, Grade::Long), plain(speaking, content, kind, Asked { kind: width, flags: 0, locale: 0 })?)
    };
    let [_, _, low, high] = words;
    Ok(Some((grade, if width == HUGE { Halves { low, high }.joined().cast_signed() } else { i64::from(low.cast_signed()) })))
}

/// 整数の商と余り。
fn quotient(speaking: &mut Speaking<'_>, sum: Sum, left: (Stored, Va), right: (Stored, Va)) -> Result<Made, Fail> {
    let width = if left.0.kind == HUGE || right.0.kind == HUGE { HUGE } else { LONG };
    let first = integer(speaking, left.0, left.1, width)?;
    let second = integer(speaking, right.0, right.1, width)?;
    let (Some((left, first)), Some((right, second))) = (first, second) else {
        return Ok(null());
    };
    divided(sum, left.with(sum, right), Division { left: first, right: second }).map_err(refused)
}

/// 番地 `at` の VARIANT の符号を返した答え。
fn opposite(speaking: &mut Speaking<'_>, at: Va) -> Result<Made, Fail> {
    let value = Stored::read(&mut guest(speaking.machine), at)?;
    if matches!(value.kind, ERROR | UNKNOWN) {
        return Ok(Made { head: Vec::new(), ..Made::failure(DISP_E_TYPEMISMATCH, &[]) });
    }
    let given = given(value)?;
    let Some(operand) = operand(speaking, given, false)? else {
        return Ok(null());
    };
    let [low, high] = value.data;
    let bits = if value.kind == TEXT { operand.amount.double().map_err(refused)?.to_bits() } else { Halves { low, high }.joined() };
    negated(&operand, bits).map_err(refused)
}

/// 答え `made` を番地 `to` の VARIANT へ書いた答え。前に入っていた値は放さず、失敗なら種類の語を 0 にする。
fn placed(speaking: &mut Speaking<'_>, to: Va, done: Result<Made, Fail>) -> Result<Answer, Halt> {
    let done = match done {
        Err(Fail::Code(code)) => Ok(Made::failure(code, &[])),
        done => done,
    };
    settled(done.and_then(|made| {
        let mut memory = guest(speaking.machine);
        memory.write(Va::new(to.get().wrapping_add(DATA)), &made.data)?;
        memory.write(to, &made.head)?;
        Ok(made.answer)
    }))
}

/// 二つの値の計算 `sum` をする関数の本体。
fn paired(mut speaking: Speaking<'_>, sum: Sum, (left, right, to): (VariantAt, VariantAt, VariantAt)) -> Result<Answer, Halt> {
    let word = to.width();
    let (left, right, to) = (left.at(), right.at(), to.at());
    let done = (|| {
        let mut memory = guest(speaking.machine);
        let (first, second) = (Stored::read(&mut memory, left)?, Stored::read(&mut memory, right)?);
        match sum {
            Sum::Add | Sum::Subtract | Sum::Multiply | Sum::Divide => arithmetic(&mut speaking, sum, (first, second, word)),
            Sum::Whole | Sum::Rest => quotient(&mut speaking, sum, (first, left), (second, right)),
        }
    })();
    placed(&mut speaking, to, done)
}

/// `VarAdd(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Refused`
/// - 後: 和。規則はこのファイルの先頭 @test(adding_and_subtracting_small_numbers) @test(sake::guests varadd::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_add(speaking: Speaking<'_>, places: (VariantAt, VariantAt, VariantAt)) -> Result<Answer, Halt> {
    paired(speaking, Sum::Add, places)
}

/// `VarSub(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Refused`
/// - 後: 差。規則はこのファイルの先頭 @test(adding_and_subtracting_small_numbers) @test(sake::guests varsub::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_sub(speaking: Speaking<'_>, places: (VariantAt, VariantAt, VariantAt)) -> Result<Answer, Halt> {
    paired(speaking, Sum::Subtract, places)
}

/// `VarMul(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Refused`
/// - 後: 積。規則はこのファイルの先頭 @test(adding_and_subtracting_small_numbers) @test(sake::guests varmul::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_mul(speaking: Speaking<'_>, places: (VariantAt, VariantAt, VariantAt)) -> Result<Answer, Halt> {
    paired(speaking, Sum::Multiply, places)
}

/// `VarDiv(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Refused`
/// - 後: 商。規則はこのファイルの先頭 @test(adding_and_subtracting_small_numbers) @test(sake::guests vardiv::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_div(speaking: Speaking<'_>, places: (VariantAt, VariantAt, VariantAt)) -> Result<Answer, Halt> {
    paired(speaking, Sum::Divide, places)
}

/// `VarIdiv(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Refused`
/// - 後: 整数の商。規則はこのファイルの先頭 @test(adding_and_subtracting_small_numbers) @test(sake::guests varidiv::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_idiv(speaking: Speaking<'_>, places: (VariantAt, VariantAt, VariantAt)) -> Result<Answer, Halt> {
    paired(speaking, Sum::Whole, places)
}

/// `VarMod(左, 右, 答え)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Refused`
/// - 後: 整数の商の余り。規則はこのファイルの先頭 @test(adding_and_subtracting_small_numbers) @test(sake::guests varmod::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_mod(speaking: Speaking<'_>, places: (VariantAt, VariantAt, VariantAt)) -> Result<Answer, Halt> {
    paired(speaking, Sum::Rest, places)
}

/// `VarNeg(値, 答え)`。
///
/// # 契約
/// - 拒む: 計算できない種類は DISP_E_BADVARTYPE、値にならない種類は DISP_E_TYPEMISMATCH。VT_ERROR と VT_UNKNOWN の失敗だけは、答えの置き場所に触れない
/// - 後: 符号を返した値を置く @test(negating_twice_is_the_number) @test(sake::guests varkinds::the_default_host_matches_windows)
///
/// # Errors
///
/// 測っていない使い方と、触れられない番地。
pub fn var_neg(mut speaking: Speaking<'_>, (value, to): (VariantAt, VariantAt)) -> Result<Answer, Halt> {
    let (value, to) = (value.at(), to.at());
    let done = opposite(&mut speaking, value);
    placed(&mut speaking, to, done)
}
