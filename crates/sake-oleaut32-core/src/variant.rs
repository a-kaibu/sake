//! ゲストの VARIANT の読み方と、VARIANT の値を数や文字列にする手順。変換の決まりは [`crate::change`]。
//!
//! 全て Windows 実機 (guest/varflag.golden・guest/varnumber.golden) で測った。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_variant::amount::Kind;
use sake_variant::decimal::Words;
use sake_variant::locale::Locale;
use sake_variant::{Refused, Unmeasured, number};
use sake_winapi::alloc::Dated;
use sake_winapi::args::LocaleNumber;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::address::Shifted;
use crate::bstr::shared::{contents, made};
use crate::cases::Oleaut32Case;
use crate::change::{Asked, BYREF, Content, DATE, DECIMAL, EMPTY, NULL, Number, Scalar, TEXT, TRUTH, from_text, number as number_of, scalar, spelled, words};
use crate::kind::{DISP_E_TYPEMISMATCH, Target, referred, target};
use crate::safearray::{DISP_E_OVERFLOW, E_INVALIDARG, Fail};

#[cfg(test)]
mod tests;

/// DISP_E_DIVBYZERO。
pub const DISP_E_DIVBYZERO: u32 = 0x8002_0012;
/// 中身の位置。
pub const DATA: u32 = 8;
/// 64 ビットの VARIANT で、中身の 8 バイトより後ろ (レコードの IRecordInfo の欄) の場所。
pub const TAIL: u32 = 16;

/// VARIANT の値を扱う関数が借りる、メモリとヒープと日付と、プロセスのコードページのロケール。
pub struct Speaking<'a> {
    /// メモリとヒープと日付。
    pub machine: &'a mut dyn Dated,
    /// 既定のロケール。
    pub default: Locale,
}

/// 参照の種類と、指す番地。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Reference {
    /// VARIANT の種類 (VT_BYREF を含む)。
    pub kind: u16,
    /// 指す番地。
    pub at: u32,
    /// レコードの IRecordInfo。
    pub info: u32,
}

/// ゲストの VARIANT。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stored {
    /// 種類。
    pub kind: u16,
    /// 中身の二語。
    pub data: [u32; 2],
    /// 全体の 16 バイト。
    pub words: Words,
}

impl Stored {
    /// 番地 `at` の VARIANT。
    ///
    /// # 契約
    /// - 後: 種類と中身 @test(a_stored_value_keeps_its_words)
    ///
    /// # Errors
    ///
    /// 読めない番地は access violation。
    pub fn read(guest: &mut Guest<'_>, at: Va) -> Result<Stored, Halt> {
        let bytes = guest.read::<16>(at)?;
        let mut words = [0; 4];
        for (word, bytes) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        let [first, _, low, high] = words;
        let [a, b, ..] = first.to_le_bytes();
        Ok(Stored { kind: u16::from_le_bytes([a, b]), data: [low, high], words: Words(words) })
    }

    /// 中身を指す参照。
    #[must_use]
    pub const fn reference(self) -> Reference {
        let [at, info] = self.data;
        Reference { kind: self.kind, at, info }
    }

    /// 番地 `at` に置かれたこの値の、中身を指す参照。元から参照なら、その参照。
    ///
    /// # 契約
    /// - 後: DECIMAL は VARIANT の始め、他は中身の位置 @test(a_value_refers_to_its_own_data)
    #[must_use]
    pub const fn own(self, at: Va) -> Reference {
        if self.kind & BYREF != 0 {
            return self.reference();
        }
        let at = if self.kind == DECIMAL { at.get() } else { Shifted { base: at.get(), by: DATA }.address() };
        Reference { kind: self.kind, at, info: 0 }
    }
}

/// 変えられない理由を、途中の終わり方にする。
///
/// # 契約
/// - 後: 失敗の HRESULT か、測っていない使い方 @test(refusals_are_failures_or_unmeasured_uses)
#[must_use]
pub fn refused(refused: Refused) -> Fail {
    let unmeasured = |case: Oleaut32Case| Fail::Halt(Halt::Refused(case.into()));
    match refused {
        Refused::Mismatch => Fail::Code(DISP_E_TYPEMISMATCH),
        Refused::Overflow => Fail::Code(DISP_E_OVERFLOW),
        Refused::DivideByZero => Fail::Code(DISP_E_DIVBYZERO),
        Refused::Invalid => Fail::Code(E_INVALIDARG),
        Refused::Unmeasured(Unmeasured::DateNotNumber) => unmeasured(Oleaut32Case::DateNotNumber),
        Refused::Unmeasured(Unmeasured::DateMarkBeforeName) => unmeasured(Oleaut32Case::DateMarkBeforeName),
    }
}

/// 参照 `from` の先の (種類, 中身)。`nested` は VARIANT の参照の先か。
fn content(guest: &mut Guest<'_>, from: Reference, nested: bool) -> Result<(u16, Content<u32>), Halt> {
    let kind = referred(from.kind);
    let Some(target) = target(from.kind) else {
        return Ok((kind, if matches!(kind, EMPTY | NULL) { Content::Nothing } else { Content::Other }));
    };
    let at = Va::new(from.at);
    let pointer = |guest: &mut Guest<'_>| guest.read::<4>(at).map(u32::from_le_bytes);
    let content = match target {
        Target::Bytes(count) => {
            let bytes = guest.read_vec(at, sake_num::host_len(count))?;
            let mut eight = [0; 8];
            for (slot, byte) in eight.iter_mut().zip(bytes) {
                *slot = byte;
            }
            let bits = u64::from_le_bytes(eight);
            let [a, b, c, d, ..] = eight;
            match Kind::of(kind) {
                Some(kind) => Content::Bits(kind, bits),
                None => Content::Error(u32::from_le_bytes([a, b, c, d])),
            }
        }
        Target::Decimal => Content::Decimal(Stored::read(guest, at)?.words.0),
        Target::Text => Content::Text(Some(pointer(guest)?).filter(|at| *at != 0)),
        Target::Object => Content::Object(Some(pointer(guest)?).filter(|at| *at != 0)),
        Target::Array => Content::Array(pointer(guest)?),
        Target::Variant if from.kind & BYREF == 0 => Content::Other,
        Target::Variant if nested => return Err(Halt::Refused(Oleaut32Case::VariantInVariant.into())),
        Target::Variant => {
            let inner = Stored::read(guest, at)?;
            return self::content(guest, inner.own(at), true);
        }
        Target::Record => Content::Other,
    };
    Ok((kind, content))
}

/// 番地 `at` の VARIANT `source` の、参照なら先の、(種類, 中身)。
///
/// # 契約
/// - 拒む: NULL の参照は DISP_E_TYPEMISMATCH、二重の VARIANT の参照は `Refused`、読めない番地は access violation
/// - 後: VARIANT の参照は、その VARIANT の種類と中身 @test(a_reference_reaches_the_value_behind_it)
///
/// # Errors
///
/// 上の拒むもの。
pub fn reached(guest: &mut Guest<'_>, source: Stored, at: Va) -> Result<(u16, Content<u32>), Fail> {
    let own = source.own(at);
    if own.at == 0 { Err(Fail::Code(DISP_E_TYPEMISMATCH)) } else { Ok(content(guest, own, false)?) }
}

/// 数か文字列 `content` (種類 `kind`、VT_EMPTY なら中身が無い) を、数か文字列にした VARIANT の四語。
///
/// # 契約
/// - 拒む: [`scalar`] の拒むもの、既定の値の要る IDispatch は `Refused`
/// - 後: 文字列は写すか読み、数は綴る。文字列を読むか作れば最後のエラーは 0 @test(a_number_read_from_its_spelling_is_the_number)
///
/// # Errors
///
/// 上の拒むもの。
pub fn plain(speaking: &mut Speaking<'_>, content: Content<u32>, kind: u16, asked: Asked) -> Result<[u32; 4], Fail> {
    let step = scalar(content, kind, asked).map_err(refused)?;
    converted(speaking, step, kind, asked)
}

/// 手順 `step` を行った VARIANT の四語。
///
/// # 契約
/// - 後: [`plain`] @test(a_number_read_from_its_spelling_is_the_number)
///
/// # Errors
///
/// [`plain`] の拒むもの。
pub fn converted(speaking: &mut Speaking<'_>, step: Scalar<u32>, kind: u16, asked: Asked) -> Result<[u32; 4], Fail> {
    match step {
        Scalar::Text(string) => text(speaking, string.absent(Absent::Omitted, 0), asked),
        Scalar::Number(content) => numbered(speaking, content, kind, asked),
        Scalar::DefaultProperty => Err(Fail::Halt(Halt::Refused(Oleaut32Case::DefaultProperty.into()))),
    }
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

/// BSTR `string` を、`asked` の文字列か数にした VARIANT の四語。
fn text(Speaking { machine, default }: &mut Speaking<'_>, string: u32, asked: Asked) -> Result<[u32; 4], Fail> {
    let bytes = contents(*machine, Va::new(string))?;
    if asked.kind == TEXT {
        return Ok(words(TEXT, u64::from(made(*machine, &bytes)?)));
    }
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let locale = locale(*default, LocaleNumber(asked.locale))?;
    if asked.kind == DATE || !number::bare(&units, asked.kind == TRUTH) {
        machine.keep_error(WinError::SUCCESS)?;
    }
    from_text(&units, asked.kind, locale, || machine.this_year()).map_err(refused)
}

/// 種類 `kind` の数か中身の無い値 `content` を、`asked` の文字列か数にした VARIANT の四語。
fn numbered(Speaking { machine, default }: &mut Speaking<'_>, content: Content<u32>, kind: u16, asked: Asked) -> Result<[u32; 4], Fail> {
    let bytes = match number_of(content, asked.kind).map_err(refused)? {
        Number::Words(made) => return Ok(made),
        Number::EmptyText => Vec::new(),
        Number::Spell(amount) => {
            machine.keep_error(WinError::SUCCESS)?;
            let locale = locale(*default, LocaleNumber(asked.locale))?;
            let text = spelled(&amount, kind, asked, locale).map_err(refused)?;
            text.encode_utf16().flat_map(u16::to_le_bytes).collect()
        }
    };
    Ok(words(TEXT, u64::from(made(*machine, &bytes)?)))
}
