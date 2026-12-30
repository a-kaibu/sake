//! 値と文字列の間の関数 (oleaut32 の `VarBstrCat`・`VarBstrFromBool`・`VarBstrFromR8`・`VarParseNumFromStr`)。
//!
//! 全て Windows 実機 (guest/varbstr.golden・guest/varparse.golden・guest/varparseedge.golden・guest/varparsefail.golden) で測った。
//! - BSTR を作る関数は、答えの置き場所に前に在った BSTR を放さない。NULL の置き場所を確かめるのは VarBstrFromBool だけ。
//! - 数の綴りは VariantChangeType と同じで、旗で小数点が変わる ([`figure`])。
//! - VarParseNumFromStr の読み方は [`sake_variant::parse`]。

use sake_variant::decimal::Precise;
use sake_variant::locale::Locale;
use sake_variant::parse::{Limits, Parsed, parse};
use sake_variant::{Halves, Refused, figure, show};
use sake_winapi::alloc::Blocks;
use sake_winapi::args::{Flags, HighHalf, LocaleNumber, LowHalf, VariantBool};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::bstr::shared::{contents, made};
use crate::cases::Oleaut32Case;
use crate::kind::DISP_E_TYPEMISMATCH;
use crate::safearray::make::guest;
use crate::safearray::{DISP_E_OVERFLOW, E_INVALIDARG, Fail, S_OK, settled};

#[cfg(test)]
mod tests;

/// LOCALE_RETURN_GENITIVE_NAMES。
const GENITIVE: u32 = 0x1000_0000;

/// 文字列を扱う関数が借りる、メモリとヒープと、プロセスのコードページのロケール。
pub struct Speaking<'a> {
    /// メモリとヒープ。
    pub machine: &'a mut dyn Blocks,
    /// 既定のロケール。
    pub default: Locale,
}

/// 変換に使うロケール。
///
/// # 契約
/// - 拒む: 測っていないロケールは `Refused`
/// - 後: 既定の番号は `default` @test(unmeasured_locales_are_refused)
///
/// # Errors
///
/// 上の拒むもの。
pub fn locale(default: Locale, LocaleNumber(id): LocaleNumber) -> Result<Locale, Halt> {
    Locale::of(id, default).ok_or(Halt::Refused(Oleaut32Case::ChangeLocale.into()))
}

/// 綴り `text` の新しい BSTR を、置き場所 `to` へ置く。
fn place(machine: &mut dyn Blocks, text: &str, to: Va) -> Result<u32, Fail> {
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let string = made(machine, &bytes)?;
    guest(machine).write(to, &string.to_le_bytes())?;
    Ok(S_OK)
}

/// `VarBstrCat(左, 右, 答え)`。
///
/// # 契約
/// - 後: 中身を繋いだ新しい BSTR (NULL は空) を置いて S_OK。取れなければ E_OUTOFMEMORY @test(joined_strings_hold_both_contents)
///
/// # Errors
///
/// 読めない中身と、触れられない番地。
pub fn var_bstr_cat(Speaking { machine, .. }: Speaking<'_>, (left, right, to): (Va, Va, Va)) -> Result<Answer, Halt> {
    let done = (|| {
        let mut joined = contents(machine, left)?;
        joined.extend(contents(machine, right)?);
        let string = made(machine, &joined)?;
        guest(machine).write(to, &string.to_le_bytes())?;
        Ok(S_OK)
    })();
    settled(done)
}

/// `VarBstrFromBool(値, ロケール, 旗, 答え)`。
///
/// # 契約
/// - 後: 置き場所が NULL なら最後のエラーを変えずに E_INVALIDARG。他は、ロケールと旗によらず、値の下の 16 ビットが 0 なら False、他は True @test(booleans_spell_by_their_low_half)
///
/// # Errors
///
/// 触れられない番地。
pub fn var_bstr_from_bool(Speaking { machine, .. }: Speaking<'_>, (value, _, _, to): (VariantBool, LocaleNumber, Flags, Va)) -> Result<Answer, Halt> {
    if to.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    settled(place(machine, figure::truth(value.0), to))
}

/// `VarBstrFromR8(値の二語, ロケール, 旗, 答え)`。
///
/// # 契約
/// - 拒む: 測っていないロケールと旗は `Refused`
/// - 後: [`figure::styled`] の綴りの新しい BSTR を置いて S_OK @test(whole_doubles_spell_their_digits) @test(sake::guests varbstr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_bstr_from_r8(Speaking { machine, default }: Speaking<'_>, (low, high, number, flags, to): (LowHalf, HighHalf, LocaleNumber, Flags, Va)) -> Result<Answer, Halt> {
    let value = f64::from_bits(Halves { low: low.0, high: high.0 }.joined());
    let locale = locale(default, number)?;
    if flags.0 & GENITIVE != 0 {
        return Err(Halt::Refused(Oleaut32Case::GenitiveFlag.into()));
    }
    settled(place(machine, &figure::styled(&show::real(value, Precise::Fifteen), locale, flags.0), to))
}

/// `VarParseNumFromStr(文字列, ロケール, 旗, NUMPARSE, 桁の入れ物)`。
///
/// # 契約
/// - 拒む: NUMPARSE か桁の入れ物が NULL なら E_INVALIDARG。測っていないロケールと読めない文字列は `Refused`
/// - 後: NULL の文字列は欄を 0 にして DISP_E_TYPEMISMATCH。数の書き方でなければ DISP_E_TYPEMISMATCH、指数が大きすぎれば DISP_E_OVERFLOW。十進として読んだ時だけ最後のエラーを 0 にする @test(a_null_text_clears_the_fields) @test(sake::guests varparse::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れられない番地。
pub fn var_parse_num_from_str(speaking: Speaking<'_>, (text, number, _, numbers, digits): (Va, LocaleNumber, Flags, Va, Va)) -> Result<Answer, Halt> {
    if numbers.get() == 0 || digits.get() == 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    settled(read(speaking, text, number, Output { numbers, digits }))
}

/// 答えの置き場所。
#[derive(Clone, Copy)]
struct Output {
    /// NUMPARSE (cDig・dwInFlags・dwOutFlags・cchUsed・nBaseShift・nPwr10 の順)。
    numbers: Va,
    /// 桁の入れ物。
    digits: Va,
}

/// 文字列を読んで、NUMPARSE の欄と桁を書く。
fn read(Speaking { machine, default }: Speaking<'_>, text: Va, number: LocaleNumber, Output { numbers, digits }: Output) -> Result<u32, Fail> {
    let mut memory = guest(machine);
    let room = u32::from_le_bytes(memory.read::<4>(numbers)?);
    let allowed = u32::from_le_bytes(memory.read::<4>(Va::new(numbers.get().wrapping_add(4)))?);
    if text.get() == 0 {
        fields(machine, numbers, 0, [0; 4])?;
        return Err(Fail::Code(DISP_E_TYPEMISMATCH));
    }
    let units = refuse_fault(memory.wide_string(text, usize::MAX), Oleaut32Case::BstrUnreadable)?.ok_or(Halt::Refused(Oleaut32Case::BstrUnreadable.into()))?;
    let locale = locale(default, number)?;
    let Parsed { verdict, digits: written, count, flags, used, shift, power, radix } = parse(&units, locale, Limits { allowed, room });
    if !radix {
        machine.keep_error(WinError::SUCCESS)?;
    }
    guest(machine).write(digits, &written)?;
    fields(machine, numbers, count, [flags, used, shift, power.cast_unsigned()])?;
    match verdict {
        Ok(()) => Ok(S_OK),
        Err(Refused::Overflow) => Err(Fail::Code(DISP_E_OVERFLOW)),
        Err(Refused::Mismatch | Refused::DivideByZero | Refused::Invalid | Refused::Unmeasured(_)) => Err(Fail::Code(DISP_E_TYPEMISMATCH)),
    }
}

/// NUMPARSE の cDig と、dwOutFlags からの四つの欄を書く。
fn fields(machine: &mut dyn Blocks, numbers: Va, count: u32, rest: [u32; 4]) -> Result<(), Fail> {
    let mut memory = guest(machine);
    memory.write(numbers, &count.to_le_bytes())?;
    let bytes: Vec<u8> = rest.iter().flat_map(|value| value.to_le_bytes()).collect();
    memory.write(Va::new(numbers.get().wrapping_add(8)), &bytes)?;
    Ok(())
}
