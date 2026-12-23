//! VARIANT の種類を変える関数 (oleaut32 の `VariantChangeType`・`VariantChangeTypeEx`)。
//!
//! 全て Windows 実機 (guest/varflag.golden・guest/varnumber.golden) で測った。
//! - 元か行き先の種類が VARIANT の種類でなければ DISP_E_BADVARTYPE。参照の元は先を読み、NULL の参照と変えられない組は DISP_E_TYPEMISMATCH。
//! - 配列の参照は、同じ種類になら参照のまま写す。他の参照の種類へは変えられない。
//! - 答えを作り終えてから行き先を空にして書く。失敗した行き先には触れず、元と行き先は同じ番地でもよい。
//! - 文字列を読むか作る変換は、失敗しても最後のエラーを 0 にする。ただし全て ASCII の、`&` で始まる数と、真偽の値にする真偽の値の綴りは、他の変換と同じく変えない。
//! - IUnknown と IDispatch の間は QueryInterface で頼み、断られた答えをそのまま返す。
//! - NULL の文字列は、文字列とバイトの配列には空として、真偽の値には E_INVALIDARG、他の数には DISP_E_TYPEMISMATCH で、最後のエラーは変えない。
//! - バイトの配列と文字列の間は、中身のバイトをそのまま写す。

use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Oleaut32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::run::CodePage;
use crate::win::oleaut32::Oleaut32;
use crate::win::oleaut32::answer::{DISP_E_BADVARTYPE, DISP_E_DIVBYZERO, DISP_E_OVERFLOW, DISP_E_TYPEMISMATCH, E_INVALIDARG, Stop, after, bytes_at, failed, word_at};
use crate::win::oleaut32::bstr;
use crate::win::oleaut32::safearray::{bytes, copy};
use crate::win::oleaut32::work::{Op, Errand, start};
use crate::guest::Va;

use super::kind::{ARRAY, BYREF, DECIMAL, Target, held, target};
use super::{DATA, Reference, Stored};

mod amount;
mod date;
mod decimal;
mod digits;
mod locale;
pub(in crate::win::oleaut32) mod math;
mod number;
mod show;
pub(in crate::win::oleaut32) mod string;

use self::amount::{Amount, Kind, Whole};
use self::decimal::{Decimal, Precise};
use self::locale::Locale;

/// 種類を変える関数。
pub static APIS: [Api; 2] = [
    api!(Oleaut32, "VariantChangeType", variant_change_type),
    api!(Oleaut32, "VariantChangeTypeEx", variant_change_type_ex),
];

/// VT_EMPTY。
const EMPTY: u16 = 0;
/// VT_NULL。
const NULL: u16 = 1;
/// VT_DATE。
const DATE: u16 = 7;
/// VT_BSTR。
const TEXT: u16 = 8;
/// VT_DISPATCH。
const DISPATCH: u16 = 9;
/// VT_ERROR。
const ERROR: u16 = 0xA;
/// VT_BOOL。
const TRUTH: u16 = 0xB;
/// VT_UNKNOWN。
const UNKNOWN: u16 = 0xD;
/// VT_ARRAY と VT_UI1。
const BYTES: u16 = ARRAY | 0x11;
/// 真偽の値を True と False で書く旗 (VARIANT_ALPHABOOL と VARIANT_LOCALBOOL)。
const SPELLED: u16 = 0x12;
/// 測った旗。
const MEASURED: u16 = 0x77;

/// 変えられない理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refused {
    /// 変えられない組か、読めない文字列 (DISP_E_TYPEMISMATCH)。
    Mismatch,
    /// 範囲の外 (DISP_E_OVERFLOW)。
    Overflow,
    /// 0 で割った (DISP_E_DIVBYZERO)。
    DivideByZero,
    /// 正しくない値 (E_INVALIDARG)。
    Invalid,
    /// 測っていない使い方。
    Case(Oleaut32Case),
}

impl Refused {
    /// API `api` の途中の答え。
    ///
    /// # 契約
    /// - 後: 失敗の HRESULT か、測っていない使い方の `End`
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self, &str) -> Stop)]
    fn stop(self, api: &'static str) -> Stop {
        match self {
            Refused::Mismatch => failed(DISP_E_TYPEMISMATCH),
            Refused::Overflow => failed(DISP_E_OVERFLOW),
            Refused::DivideByZero => failed(DISP_E_DIVBYZERO),
            Refused::Invalid => failed(E_INVALIDARG),
            Refused::Case(case) => unsupported(api, case).into(),
        }
    }
}

/// 頼まれた変換。
#[derive(Debug, Clone, Copy)]
struct Asked {
    /// 行き先の種類。
    kind: u16,
    /// 旗。
    flags: u16,
    /// ロケールの番号。
    locale: u32,
}

/// 元の値の中身。
#[derive(Debug, Clone, PartialEq)]
enum Content {
    /// 中身の無い値 (VT_EMPTY と VT_NULL)。
    Nothing,
    /// 数の種類の下の 8 バイト。
    Bits(Kind, u64),
    /// VT_ERROR の値。
    Error(u32),
    /// DECIMAL の四語。
    Decimal([u32; 4]),
    /// BSTR の番地。
    Text(u32),
    /// オブジェクトの番地。
    Object(u32),
    /// SAFEARRAY の番地。
    Array(u32),
    /// 変えられない種類。
    Other,
}

/// 参照 `from` の先の (種類, 中身)。`nested` は VARIANT の参照の先か。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、二重の VARIANT の参照は `Unsupported`、kome の失敗なら `End`
/// - 後: VARIANT の参照は、その VARIANT の種類と中身 @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Reference, bool) -> Result<(u16, Content), Stop>)]
fn content(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, from: Reference, nested: bool) -> Result<(u16, Content), Stop> {
    let kind = from.kind & !BYREF;
    let Some(target) = target(from.kind) else {
        return Ok((kind, if matches!(kind, EMPTY | NULL) { Content::Nothing } else { Content::Other }));
    };
    let content = match target {
        Target::Bytes(count) => {
            let mut bytes = bytes_at(ctx, Va::new(from.at), count)?;
            bytes.resize(8, 0);
            let bits = bytes.first_chunk::<8>().map_or(0, |bytes| u64::from_le_bytes(*bytes));
            Kind::of(kind).map_or_else(|| Content::Error(sake_cpu::alu::low32(bits)), |kind| Content::Bits(kind, bits))
        }
        Target::Decimal => Content::Decimal(ctx.read_or_raise::<[u32; 4]>(Va::new(from.at))?.map_err(Stop::Answer)?),
        Target::Text => Content::Text(word_at(ctx, from.at)?),
        Target::Object => Content::Object(word_at(ctx, from.at)?),
        Target::Array => Content::Array(word_at(ctx, from.at)?),
        Target::Variant if from.kind & BYREF == 0 => Content::Other,
        Target::Variant if nested => return Err(unsupported(api, Oleaut32Case::VariantInVariant).into()),
        Target::Variant => {
            let inner = Stored::read(ctx, from.at)?;
            return content(ctx, api, own(inner, from.at), true);
        }
        Target::Record => Content::Other,
    };
    Ok((kind, content))
}

/// 番地 `at` の VARIANT `value` の中身を指す参照。元から参照なら、その参照。
///
/// # 契約
/// - 後: DECIMAL は VARIANT の先頭から、他は中身の位置を指す
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットで回る和)
#[flux_rs::spec(fn(Stored, u32) -> Reference)]
const fn own(value: Stored, at: u32) -> Reference {
    if value.kind & BYREF != 0 {
        return value.reference();
    }
    let at = if value.kind == DECIMAL { at } else { after(at, DATA).get() };
    Reference { kind: value.kind, at, info: 0 }
}

/// 書き終えた答えを行き先へ置く手順を積む。
///
/// # 契約
/// - 後: 行き先を空にしてから、VARIANT の四語 `words` を書く @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: work
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Errand, u32, [u32; 4]))]
fn deliver(work: &mut Errand, to: u32, words: [u32; 4]) {
    work.next(&[Op::Clear { at: to, quiet: false }, Op::Store { to, words }]);
}

/// 種類 `kind` と中身の 8 バイト `bits` の、VARIANT の四語。
///
/// # 契約
/// - 後: 予約の語は 0
///
/// 篩型で絞らない: 値はどの値でも (語に分けるだけ)
#[flux_rs::spec(fn(u16, u64) -> [u32; 4])]
fn words(kind: u16, bits: u64) -> [u32; 4] {
    [u32::from(kind), 0, sake_cpu::alu::low32(bits), sake_cpu::alu::low32(bits >> 32)]
}

/// 番地 `from` の VARIANT を、種類 `asked` にして番地 `to` へ書く手順を積む。
///
/// # 契約
/// - 拒む: 規則はこのファイルの先頭。測っていない旗とロケールは `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varflag::the_default_host_matches_windows) @test(sake::guests varnumber::the_default_host_matches_windows)
/// - 変える: ctx, work
/// - 失敗: 変えうる ctx, work — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32, Asked) -> Result<(), Stop>)]
fn change(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, to: u32, from: u32, asked: Asked) -> Result<(), Stop> {
    let api = work.api();
    if asked.flags & !MEASURED != 0 {
        return Err(unsupported(api, Oleaut32Case::ChangeFlags).into());
    }
    let source = Stored::read(ctx, from)?;
    if held(source.kind).is_none() || held(asked.kind).is_none() {
        return Err(failed(DISP_E_BADVARTYPE));
    }
    if source.kind == asked.kind && source.kind & (BYREF | ARRAY) == BYREF | ARRAY {
        deliver(work, to, words(asked.kind, u64::from(source.data[0])));
        return Ok(());
    }
    let wanted = Kind::of(asked.kind).is_some() || matches!(asked.kind, EMPTY | NULL | TEXT | DISPATCH | ERROR | UNKNOWN | BYTES);
    if !wanted {
        return Err(failed(DISP_E_TYPEMISMATCH));
    }
    let (kind, content) = reached(ctx, api, source, from)?;
    let mismatch = || Err(failed(DISP_E_TYPEMISMATCH));
    let made = match (content, asked.kind) {
        (Content::Nothing, NULL) => words(NULL, 0),
        (Content::Nothing, EMPTY) if kind == EMPTY => words(EMPTY, 0),
        (Content::Nothing, DISPATCH | UNKNOWN | ERROR | BYTES) => return mismatch(),
        (Content::Nothing, _) if kind == NULL => return mismatch(),
        (Content::Bits(..) | Content::Decimal(_) | Content::Text(_) | Content::Object(_), EMPTY | NULL) => words(asked.kind, 0),
        (Content::Bits(_, bits), same) if same == kind => words(kind, bits),
        (Content::Decimal(four), DECIMAL) => four,
        (Content::Error(value), ERROR) => words(ERROR, u64::from(value)),
        (Content::Text(string), BYTES) => {
            let contents = bstr::contents(ctx, api, string)?;
            ctx.set_last_error(WinError::SUCCESS)?;
            words(BYTES, u64::from(bytes::make(ctx, api, &contents)?))
        }
        (Content::Array(array), BYTES) if kind == BYTES => {
            words(BYTES, u64::from(copy::plain(ctx, api, array)?))
        }
        (Content::Array(array), TEXT) if kind == BYTES => {
            let contents = bytes::contents(ctx, api, array)?;
            words(TEXT, u64::from(bstr::made(ctx, api, contents)?))
        }
        (Content::Object(object), DISPATCH | UNKNOWN) => {
            if object == 0 || kind == asked.kind {
                deliver(work, to, words(asked.kind, u64::from(object)));
                work.next(&[Op::Keep(object)]);
            } else {
                work.next(&[Op::Ask { object, kind: asked.kind, to }]);
            }
            return Ok(());
        }
        (_, DISPATCH | ERROR | UNKNOWN | BYTES) => return mismatch(),
        (content, _) => plain(ctx, api, content, kind, asked)?,
    };
    deliver(work, to, made);
    Ok(())
}

/// 番地 `from` の VARIANT `source` の、参照なら先の、(種類, 中身)。
///
/// # 契約
/// - 拒む: NULL の参照は DISP_E_TYPEMISMATCH、[`content`] の拒むもの
/// - 後: [`content`] @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Stored, u32) -> Result<(u16, Content), Stop>)]
fn reached(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, source: Stored, from: u32) -> Result<(u16, Content), Stop> {
    let own = own(source, from);
    if own.at == 0 { Err(failed(DISP_E_TYPEMISMATCH)) } else { content(ctx, api, own, false) }
}

/// 種類 `kind` の中身 `content` を、数か文字列にした VARIANT の四語。
///
/// # 契約
/// - 拒む: 配列・VT_ERROR・オブジェクトは DISP_E_TYPEMISMATCH、[`value`] の拒むもの。既定の値の要る IDispatch は `Unsupported`、kome の失敗なら `End`
/// - 後: [`value`] @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Content, u16, Asked) -> Result<[u32; 4], Stop>)]
fn plain(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, content: Content, kind: u16, asked: Asked) -> Result<[u32; 4], Stop> {
    match content {
        Content::Object(object) if kind == DISPATCH && object != 0 && wants_value(asked.kind) => Err(unsupported(api, Oleaut32Case::DefaultProperty).into()),
        Content::Array(_) | Content::Error(_) | Content::Object(_) | Content::Other => Err(failed(DISP_E_TYPEMISMATCH)),
        Content::Nothing | Content::Bits(..) | Content::Decimal(_) | Content::Text(_) => value(ctx, api, content, kind, asked),
    }
}

/// 種類 `kind` が、オブジェクトの既定の値を要るか。
///
/// # 契約
/// - 後: 数か文字列なら真
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
#[flux_rs::spec(fn(u16) -> bool)]
const fn wants_value(kind: u16) -> bool {
    Kind::of(kind).is_some() || kind == TEXT
}

/// 数か文字列 `content` (種類 `kind`、VT_EMPTY なら中身が無い) を、数か文字列にした VARIANT の四語。
///
/// # 契約
/// - 拒む: [`Amount::to`]・[`number::read`]・[`date`] の拒むもの。測っていないロケールは `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varnumber::the_default_host_matches_windows) @test(sake::guests vartext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Content, u16, Asked) -> Result<[u32; 4], Stop>)]
fn value(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, content: Content, kind: u16, asked: Asked) -> Result<[u32; 4], Stop> {
    if let Content::Text(string) = content {
        if string == 0 && asked.kind != TEXT {
            return Err(if asked.kind == TRUTH { Refused::Invalid } else { Refused::Mismatch }.stop(api));
        }
        let contents = bstr::contents(ctx, api, string)?;
        if asked.kind == TEXT {
            return Ok(words(TEXT, u64::from(bstr::made(ctx, api, contents)?)));
        }
        let units: Vec<u16> = contents.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
        let locale = locale(ctx, api, asked)?;
        if asked.kind == DATE || !number::bare(&units, asked.kind == TRUTH) {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        return from_text(ctx, &units, asked.kind, locale).map_err(|refused| refused.stop(api));
    }
    let amount = match content {
        Content::Bits(kind, bits) => amount(kind, bits),
        Content::Decimal(four) => Amount::Decimal(Decimal::read(four).ok_or(failed(E_INVALIDARG))?),
        _ if asked.kind == TEXT => {
            return Ok(words(TEXT, u64::from(bstr::made(ctx, api, Vec::new())?)));
        }
        Content::Nothing | Content::Error(_) | Content::Text(_) | Content::Object(_) | Content::Array(_) | Content::Other => Amount::Whole(Whole::Long, 0),
    };
    if asked.kind == TEXT {
        ctx.set_last_error(WinError::SUCCESS)?;
        let locale = locale(ctx, api, asked)?;
        let text = spelled(&amount, kind, asked.flags, locale).map_err(|refused| refused.stop(api))?;
        let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        return Ok(words(TEXT, u64::from(bstr::made(ctx, api, bytes)?)));
    }
    number_words(&amount, asked.kind).map_err(|refused| refused.stop(api))
}

/// 数 `amount` を種類 `kind` にした VARIANT の四語。
///
/// # 契約
/// - 拒む: [`Amount::to`] の拒むもの。数の種類でなければ DISP_E_TYPEMISMATCH
/// - 後: [`Amount::to`] @test(sake::guests varnumber::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
#[flux_rs::spec(fn(&Amount, u16) -> Result<[u32; 4], Refused>)]
fn number_words(amount: &Amount, kind: u16) -> Result<[u32; 4], Refused> {
    Ok(match amount.to(Kind::of(kind).ok_or(Refused::Mismatch)?)? {
        amount::Stored::Bits(bits) => words(kind, bits),
        amount::Stored::Decimal(decimal) => decimal.words(kind),
    })
}

/// 種類 `kind` の下の 8 バイト `bits` の数。
///
/// # 契約
/// - 後: 種類の幅の外のビットは見ない @test(sake::guests varnumber::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットはどの値でも (種類の幅で切るだけ)
#[flux_rs::spec(fn(Kind, u64) -> Amount)]
fn amount(kind: Kind, bits: u64) -> Amount {
    let [a, b, ..] = bits.to_le_bytes();
    match kind {
        Kind::Whole(whole) => Amount::Whole(whole, whole.value(bits)),
        Kind::Single => Amount::Real(f64::from(f32::from_bits(sake_cpu::alu::low32(bits))), Precise::Seven),
        Kind::Double | Kind::Date => Amount::Real(f64::from_bits(bits), Precise::Fifteen),
        Kind::Money => Amount::Money(bits.cast_signed()),
        Kind::Truth => Amount::Truth(i16::from_le_bytes([a, b])),
        Kind::Decimal => Amount::Whole(Whole::Long, 0),
    }
}

/// 文字列 `units` を種類 `kind` の数にした VARIANT の四語。
///
/// # 契約
/// - 拒む: 読めない文字列は DISP_E_TYPEMISMATCH、範囲の外は DISP_E_OVERFLOW
/// - 後: 日時は [`date`]、真偽の値は綴りか数、他は数 @test(sake::guests vartext::the_default_host_matches_windows) @test(sake::guests varday::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 今の年を読んだ後で止まる (ゲストのメモリは変えない)
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &[u16], u16, Locale) -> Result<[u32; 4], Refused>)]
fn from_text(ctx: &mut Ctx<'_, '_, Oleaut32>, units: &[u16], kind: u16, locale: Locale) -> Result<[u32; 4], Refused> {
    if kind == DATE {
        return date::read(units, locale, this_year(ctx)).map(|value| words(DATE, value.to_bits()));
    }
    if kind == TRUTH && let Some(truth) = number::truth(units, locale) {
        return Ok(words(TRUTH, if truth { 0xFFFF } else { 0 }));
    }
    number_words(&Amount::Text(number::read(units, locale)?), kind)
}

/// 種類 `kind` の数 `amount` の文字列。
///
/// # 契約
/// - 拒む: 日時は [`date::show`] の拒むもの
/// - 後: 真偽の値は、旗が在るか日本語なら True か False、他は -1 か 0 @test(sake::guests varflag::the_default_host_matches_windows) @test(sake::guests varjapan::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類と旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Amount, u16, u16, Locale) -> Result<String, Refused>)]
fn spelled(amount: &Amount, kind: u16, flags: u16, locale: Locale) -> Result<String, Refused> {
    Ok(match amount {
        Amount::Truth(value) if flags & SPELLED != 0 => (if *value == 0 { "False" } else { "True" }).to_owned(),
        Amount::Truth(value) => value.to_string(),
        Amount::Real(value, _) if kind == DATE => date::show(*value, locale)?,
        Amount::Real(value, precise) => show::real(*value, *precise),
        Amount::Whole(_, value) => value.to_string(),
        Amount::Money(_) | Amount::Decimal(_) | Amount::Text(_) => show::decimal(amount.decimal()?),
    })
}

/// 変換に使うロケール。
///
/// # 契約
/// - 拒む: 測っていないロケールは `Unsupported`
/// - 後: 既定は、コードページが日本語なら日本語、西欧なら英語 @test(sake::guests varflag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&Ctx<Oleaut32>, &str, Asked) -> Result<Locale, End>)]
fn locale(ctx: &Ctx<'_, '_, Oleaut32>, api: &'static str, asked: Asked) -> Result<Locale, End> {
    let default = match ctx.core().code_page {
        CodePage::Japanese => Locale::Japanese,
        CodePage::Western => Locale::English,
    };
    Locale::of(asked.locale, default).ok_or(unsupported(api, Oleaut32Case::ChangeLocale))
}

/// 地方時の今年。
///
/// # 契約
/// - 後: ホストの壁時計の年 @test(sake::guests varday::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>) -> u32)]
fn this_year(ctx: &mut Ctx<'_, '_, Oleaut32>) -> u32 {
    let (year, _, _) = crate::win::kernel32::clock::today(ctx.env());
    sake_cpu::alu::low32(year)
}

/// QueryInterface の答え `object` を、番地 `to` へ種類 `kind` で置く手順を積む。
///
/// # 契約
/// - 後: 行き先を空にしてから書く @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: work
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Errand, u32, u16, u32))]
pub(in crate::win::oleaut32) fn given(work: &mut Errand, to: u32, kind: u16, object: u32) {
    deliver(work, to, words(kind, u64::from(object)));
}

/// QueryInterface で頼む、種類 `kind` の IID。
///
/// # 契約
/// - 後: VT_DISPATCH は IID_IDispatch、他は IID_IUnknown @test(sake::guests varflag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u16) -> [u8; 16])]
pub(in crate::win::oleaut32) const fn interface(kind: u16) -> [u8; 16] {
    let first = if kind == DISPATCH { [0x00, 0x04, 0x02, 0x00] } else { [0; 4] };
    let [a, b, c, d] = first;
    [a, b, c, d, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]
}

/// `VariantChangeType(行き先, 元, 旗, 種類)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 既定のロケールの [`change`] @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn variant_change_type(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from, flags, kind): (u32, u32, u32, u32)) -> Result<Reply, End> {
    changed(ctx, "VariantChangeType", (to, from), (0, flags, kind))
}

/// `VariantChangeTypeEx(行き先, 元, ロケール, 旗, 種類)`。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`change`] @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn variant_change_type_ex(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from, locale, flags, kind): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    changed(ctx, "VariantChangeTypeEx", (to, from), (locale, flags, kind))
}

/// 種類を変える二つの関数の本体。
///
/// # 契約
/// - 拒む: 測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 旗と種類は下の 16 ビットだけを見て [`change`] @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 手順の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, (u32, u32), (u32, u32, u32)) -> Result<Reply, End>)]
fn changed(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, (to, from): (u32, u32), (locale, flags, kind): (u32, u32, u32)) -> Result<Reply, End> {
    let short = |word: u32| {
        let [a, b, ..] = word.to_le_bytes();
        u16::from_le_bytes([a, b])
    };
    let mut work = Errand::new(api);
    let first = change(ctx, &mut work, to, from, Asked { kind: short(kind), flags: short(flags), locale });
    start(ctx, work, first)
}
