//! `VariantChangeType` の計算: 元の値の中身と行き先の種類から、何をするかと書く四語を決める。
//!
//! 全て Windows 実機 (guest/varflag.golden・guest/varnumber.golden) で測った。
//! - 配列や VT_ERROR やオブジェクトから数や文字列へは変えられない。オブジェクトの既定の値が要る変換は測っていない。
//! - NULL の文字列は、文字列とバイトの配列には空として、真偽の値には E_INVALIDARG、他の数には DISP_E_TYPEMISMATCH。
//! - VT_EMPTY は空の文字列と 0 に、VT_NULL は VT_NULL だけになる。

use sake_variant::amount::{self, Amount, Kind, Whole};
use sake_variant::decimal::{Decimal, Precise};
use sake_variant::locale::Locale;
use sake_variant::{Refused, date, number, show};

/// VT_EMPTY。
pub const EMPTY: u16 = 0;
/// VT_NULL。
pub const NULL: u16 = 1;
/// VT_DATE。
pub const DATE: u16 = sake_variant::DATE;
/// VT_BSTR。
pub const TEXT: u16 = 8;
/// VT_DISPATCH。
pub const DISPATCH: u16 = 9;
/// VT_ERROR。
pub const ERROR: u16 = 0xA;
/// VT_BOOL。
pub const TRUTH: u16 = 0xB;
/// VT_UNKNOWN。
pub const UNKNOWN: u16 = 0xD;
/// VT_DECIMAL。
pub const DECIMAL: u16 = 0xE;
/// VT_UI1。
const BYTE: u16 = 0x11;
/// VT_ARRAY の旗。
pub const ARRAY: u16 = 0x2000;
/// VT_BYREF の旗。
pub const BYREF: u16 = 0x4000;
/// VT_ARRAY と VT_UI1。
pub const BYTES: u16 = ARRAY | BYTE;
/// 真偽の値を True と False で書く旗 (VARIANT_ALPHABOOL と VARIANT_LOCALBOOL)。
const SPELLED: u16 = 0x12;
/// 測った旗。
pub const MEASURED: u16 = 0x77;

/// 頼まれた変換。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked {
    /// 行き先の種類。
    pub kind: u16,
    /// 旗。
    pub flags: u16,
    /// ロケールの番号。
    pub locale: u32,
}

/// 元の値の中身。`M` はゲストのメモリの番地。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content<M> {
    /// 中身の無い値 (VT_EMPTY と VT_NULL)。
    Nothing,
    /// 数の種類の下の 8 バイト。
    Bits(Kind, u64),
    /// VT_ERROR の値。
    Error(u32),
    /// DECIMAL の四語。
    Decimal([u32; 4]),
    /// BSTR。NULL なら `None`。
    Text(Option<M>),
    /// オブジェクト。NULL なら `None`。
    Object(Option<M>),
    /// SAFEARRAY。
    Array(M),
    /// 変えられない種類。
    Other,
}

/// [`plan`] が決めた、することの一つ。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan<M> {
    /// この四語を書くだけ。
    Write([u32; 4]),
    /// 文字列の中身を、バイトの配列にする。
    BytesOfText(Option<M>),
    /// バイトの配列を写す。
    CopyBytes(M),
    /// バイトの配列の中身を、文字列にする。
    TextOfBytes(M),
    /// オブジェクトをそのまま書き、参照を増やす。
    KeepObject(Option<M>),
    /// オブジェクトに行き先の種類の口を QueryInterface で頼む。
    AskObject(M),
    /// 数か文字列にする。
    Scalar(Scalar<M>),
}

/// [`scalar`] が決めた、数か文字列にする手順。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scalar<M> {
    /// 文字列を写すか数に読む。
    Text(Option<M>),
    /// 数か中身の無い値を変える。
    Number(Content<M>),
    /// オブジェクトの既定の値が要る (測っていない)。
    DefaultProperty,
}

/// 種類 `source` の中身 `content` を、`asked` の種類にする手順。`asked.kind` は変えられる種類。
///
/// # 契約
/// - 拒む: 変えられない組は DISP_E_TYPEMISMATCH、NULL の文字列から真偽の値は E_INVALIDARG、他の数は DISP_E_TYPEMISMATCH
/// - 後: 規則はこのファイルの先頭 @test(objects_only_move_between_the_object_kinds) @test(sake::guests varflag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (比べるだけ)
pub fn plan<M>(content: Content<M>, source: u16, asked: Asked) -> Result<Plan<M>, Refused> {
    let target = asked.kind;
    Ok(match (content, target) {
        (Content::Nothing, NULL) => Plan::Write(words(NULL, 0)),
        (Content::Nothing, EMPTY) if source == EMPTY => Plan::Write(words(EMPTY, 0)),
        (Content::Nothing, DISPATCH | UNKNOWN | ERROR | BYTES) => return Err(Refused::Mismatch),
        (Content::Nothing, _) if source == NULL => return Err(Refused::Mismatch),
        (Content::Bits(..) | Content::Decimal(_) | Content::Text(_) | Content::Object(_), EMPTY | NULL) => Plan::Write(words(target, 0)),
        (Content::Bits(_, bits), same) if same == source => Plan::Write(words(source, bits)),
        (Content::Decimal(four), DECIMAL) => Plan::Write(four),
        (Content::Error(value), ERROR) => Plan::Write(words(ERROR, u64::from(value))),
        (Content::Text(string), BYTES) => Plan::BytesOfText(string),
        (Content::Array(array), BYTES) if source == BYTES => Plan::CopyBytes(array),
        (Content::Array(array), TEXT) if source == BYTES => Plan::TextOfBytes(array),
        (Content::Object(object), DISPATCH | UNKNOWN) => match object {
            Some(object) if source != target => Plan::AskObject(object),
            object @ (Some(_) | None) => Plan::KeepObject(object),
        },
        (_, DISPATCH | ERROR | UNKNOWN | BYTES) => return Err(Refused::Mismatch),
        (content, _) => Plan::Scalar(scalar(content, source, asked)?),
    })
}

/// 種類 `source` の中身 `content` を、数か文字列の種類 `asked.kind` にする手順。
///
/// # 契約
/// - 拒む: 配列・VT_ERROR・オブジェクトは DISP_E_TYPEMISMATCH、NULL の文字列は [`plan`] の拒むもの
/// - 後: 規則はこのファイルの先頭 @test(objects_only_move_between_the_object_kinds) @test(sake::guests varnumber::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (比べるだけ)
pub fn scalar<M>(content: Content<M>, source: u16, asked: Asked) -> Result<Scalar<M>, Refused> {
    let target = asked.kind;
    Ok(match content {
        Content::Object(Some(_)) if source == DISPATCH && wants_value(target) => Scalar::DefaultProperty,
        Content::Array(_) | Content::Error(_) | Content::Object(_) | Content::Other => return Err(Refused::Mismatch),
        Content::Text(None) if target == TRUTH => return Err(Refused::Invalid),
        Content::Text(None) if target != TEXT => return Err(Refused::Mismatch),
        Content::Text(string) => Scalar::Text(string),
        content @ (Content::Nothing | Content::Bits(..) | Content::Decimal(_)) => Scalar::Number(content),
    })
}

/// 種類 `kind` が、オブジェクトの既定の値を要るか。
const fn wants_value(kind: u16) -> bool {
    Kind::of(kind).is_some() || kind == TEXT
}

/// 数か中身の無い値の行き先。
#[derive(Debug, Clone, PartialEq)]
pub enum Number {
    /// 空の文字列を作る。
    EmptyText,
    /// この数の文字列を作る。
    Spell(Amount),
    /// この四語を書く。
    Words([u32; 4]),
}

/// 数か中身の無い値 `content` を、種類 `kind` にする。
///
/// # 契約
/// - 拒む: 読めない DECIMAL は E_INVALIDARG、[`Amount::to`] の拒むもの、数でも文字列でもない行き先は DISP_E_TYPEMISMATCH
/// - 後: 中身の無い値は空の文字列か 0 @test(whole_numbers_of_another_width_overflow_outside_their_range) @test(sake::guests varnumber::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
pub fn number<M>(content: Content<M>, kind: u16) -> Result<Number, Refused> {
    let amount = match content {
        Content::Bits(from, bits) => amount(from, bits),
        Content::Decimal(four) => Amount::Decimal(Decimal::read(four).ok_or(Refused::Invalid)?),
        Content::Nothing | Content::Error(_) | Content::Text(_) | Content::Object(_) | Content::Array(_) | Content::Other => {
            if kind == TEXT {
                return Ok(Number::EmptyText);
            }
            Amount::Whole(Whole::Long, 0)
        }
    };
    if kind == TEXT {
        return Ok(Number::Spell(amount));
    }
    number_words(&amount, kind).map(Number::Words)
}

/// 種類 `kind` の中身の 8 バイト `bits` の、VARIANT の四語。
///
/// # 契約
/// - 後: 一語目は種類、三語目と四語目は `bits` の下と上 @test(words_carry_the_kind_and_the_bits)
///
/// 篩型で絞らない: ビットはどの値でも (分けて写すだけ)
#[must_use]
pub fn words(kind: u16, bits: u64) -> [u32; 4] {
    let [a, b, c, d, e, f, g, h] = bits.to_le_bytes();
    [u32::from(kind), 0, u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])]
}

/// 数 `amount` を種類 `kind` にした VARIANT の四語。
///
/// # 契約
/// - 拒む: [`Amount::to`] の拒むもの。数の種類でなければ DISP_E_TYPEMISMATCH
/// - 後: [`Amount::to`] @test(a_spelled_whole_number_reads_back) @test(sake::guests varnumber::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
pub fn number_words(amount: &Amount, kind: u16) -> Result<[u32; 4], Refused> {
    Ok(match amount.to(Kind::of(kind).ok_or(Refused::Mismatch)?)? {
        amount::Stored::Bits(bits) => words(kind, bits),
        amount::Stored::Decimal(decimal) => decimal.words(kind),
    })
}

/// 種類 `kind` の下の 8 バイト `bits` の数。
///
/// # 契約
/// - 後: 種類の幅の外のビットは見ない @test(whole_numbers_of_another_width_overflow_outside_their_range)
///
/// 篩型で絞らない: ビットはどの値でも (種類の幅で切るだけ)
#[must_use]
pub fn amount(kind: Kind, bits: u64) -> Amount {
    let [a, b, c, d, ..] = bits.to_le_bytes();
    match kind {
        Kind::Whole(whole) => Amount::Whole(whole, whole.value(bits)),
        Kind::Single => Amount::Real(f64::from(f32::from_le_bytes([a, b, c, d])), Precise::Seven),
        Kind::Double | Kind::Date => Amount::Real(f64::from_bits(bits), Precise::Fifteen),
        Kind::Money => Amount::Money(bits.cast_signed()),
        Kind::Truth => Amount::Truth(i16::from_le_bytes([a, b])),
        Kind::Decimal => Amount::Whole(Whole::Long, 0),
    }
}

/// 文字列 `units` を種類 `kind` の数にした VARIANT の四語。`year` は日時を読むときだけ呼ぶ今年。
///
/// # 契約
/// - 拒む: 読めない文字列は DISP_E_TYPEMISMATCH、範囲の外は DISP_E_OVERFLOW
/// - 後: 日時は [`date`]、真偽の値は綴りか数、他は数 @test(a_spelled_whole_number_reads_back) @test(sake::guests vartext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
pub fn from_text(units: &[u16], kind: u16, locale: Locale, year: impl FnOnce() -> u32) -> Result<[u32; 4], Refused> {
    if kind == DATE {
        return date::read(units, locale, year()).map(|value| words(DATE, value.to_bits()));
    }
    if kind == TRUTH && let Some(truth) = number::truth(units, locale) {
        return Ok(words(TRUTH, if truth { 0xFFFF } else { 0 }));
    }
    number_words(&Amount::Text(number::read(units, locale)?), kind)
}

/// 種類 `source` の数 `amount` の、旗 `asked.flags` の文字列。
///
/// # 契約
/// - 拒む: 日時は [`date::show`] の拒むもの
/// - 後: 真偽の値は、旗が在るか日本語なら True か False、他は -1 か 0 @test(a_spelled_whole_number_reads_back) @test(sake::guests varflag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類と旗はどの値でも (比べるだけ)
pub fn spelled(amount: &Amount, source: u16, asked: Asked, locale: Locale) -> Result<String, Refused> {
    Ok(match amount {
        Amount::Truth(value) if asked.flags & SPELLED != 0 => (if *value == 0 { "False" } else { "True" }).to_owned(),
        Amount::Truth(value) => value.to_string(),
        Amount::Real(value, _) if source == DATE => date::show(*value, locale)?,
        Amount::Real(value, precise) => show::real(*value, *precise),
        Amount::Whole(_, value) => value.to_string(),
        Amount::Money(_) | Amount::Decimal(_) | Amount::Text(_) => show::decimal(amount.decimal()?),
    })
}

/// QueryInterface で頼む、種類 `kind` の IID。
///
/// # 契約
/// - 後: VT_DISPATCH は IID_IDispatch、他は IID_IUnknown @test(sake::guests varflag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (比べるだけ)
#[must_use]
pub const fn interface(kind: u16) -> [u8; 16] {
    let first = if kind == DISPATCH { [0x00, 0x04, 0x02, 0x00] } else { [0; 4] };
    let [a, b, c, d] = first;
    [a, b, c, d, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]
}

#[cfg(test)]
mod tests;
