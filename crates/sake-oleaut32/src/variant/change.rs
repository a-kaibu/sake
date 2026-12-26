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

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Flags, LocaleNumber as LocaleId, ValueType};
use crate::cases::Oleaut32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::run::CodePage;
use crate::Oleaut32;
use crate::answer::{DISP_E_BADVARTYPE, DISP_E_DIVBYZERO, DISP_E_OVERFLOW, DISP_E_TYPEMISMATCH, E_INVALIDARG, Stop, after, bytes_at, failed, word_at};
use crate::bstr;
use crate::safearray::{bytes, copy};
use crate::work::{Called, Op, Errand, start};
use sake::guest::Va;

use super::kind::{Target, held, target};
use super::{DATA, Reference, Stored};

pub(crate) mod compare;
pub(crate) mod math;
pub(crate) mod string;
use sake_num::{Absent, OrAbsent};
use sake_oleaut32_core::change::{Asked, BYREF, BYTES, Content, DATE, DECIMAL, DISPATCH, EMPTY, ERROR, MEASURED, NULL, Number, Plan, Scalar, TEXT, TRUTH, UNKNOWN, ARRAY, amount, from_text, number as number_of, plan, scalar, spelled, words};
use sake_variant::amount::Kind;
use sake_variant::locale::Locale;
use sake_variant::{Refused, Unmeasured, number};

/// 種類を変える関数。
pub static APIS: [Api; 2] = [
    api!(Oleaut32, "VariantChangeType", variant_change_type),
    api!(Oleaut32, "VariantChangeTypeEx", variant_change_type_ex),
];

/// 変えられない理由を、API の途中の答えにする。
trait Stops {
    /// API `api` の途中の答え。
    fn stop(self, api: &'static str) -> Stop;
}

impl Stops for Refused {
    fn stop(self, api: &'static str) -> Stop {
        match self {
            Refused::Mismatch => failed(DISP_E_TYPEMISMATCH),
            Refused::Overflow => failed(DISP_E_OVERFLOW),
            Refused::DivideByZero => failed(DISP_E_DIVBYZERO),
            Refused::Invalid => failed(E_INVALIDARG),
            Refused::Unmeasured(Unmeasured::DateNotNumber) => unsupported(api, Oleaut32Case::DateNotNumber).into(),
            Refused::Unmeasured(Unmeasured::DateMarkBeforeName) => unsupported(api, Oleaut32Case::DateMarkBeforeName).into(),
        }
    }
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Reference, bool) -> Result<(u16, Content<u32>), Stop>)]
fn content(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, from: Reference, nested: bool) -> Result<(u16, Content<u32>), Stop> {
    let kind = from.kind & !BYREF;
    let Some(target) = target(from.kind) else {
        return Ok((kind, if matches!(kind, EMPTY | NULL) { Content::Nothing } else { Content::Other }));
    };
    let content = match target {
        Target::Bytes(count) => {
            let bytes = bytes_at(ctx, Va::new(from.at), count)?;
            let mut eight = [0; 8];
            for (slot, byte) in eight.iter_mut().zip(bytes) {
                *slot = byte;
            }
            let bits = u64::from_le_bytes(eight);
            match Kind::of(kind) {
                Some(kind) => Content::Bits(kind, bits),
                None => Content::Error(sake_cpu::alu::low32(bits)),
            }
        }
        Target::Decimal => Content::Decimal(ctx.read_or_raise::<[u32; 4]>(Va::new(from.at))?.map_err(Stop::Answer)?),
        Target::Text => Content::Text(Some(word_at(ctx, from.at)?).filter(|at| *at != 0)),
        Target::Object => Content::Object(Some(word_at(ctx, from.at)?).filter(|at| *at != 0)),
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
    let made = match plan(content, kind, asked).map_err(|refused| refused.stop(api))? {
        Plan::Write(made) => made,
        Plan::BytesOfText(string) => {
            let contents = bstr::contents(ctx, api, string.absent(Absent::Omitted, 0))?;
            ctx.set_last_error(WinError::SUCCESS)?;
            words(BYTES, u64::from(bytes::make(ctx, api, &contents)?))
        }
        Plan::CopyBytes(array) => words(BYTES, u64::from(copy::plain(ctx, api, array)?)),
        Plan::TextOfBytes(array) => {
            let contents = bytes::contents(ctx, api, array)?;
            words(TEXT, u64::from(bstr::made(ctx, api, contents)?))
        }
        Plan::KeepObject(object) => {
            let object = object.absent(Absent::Omitted, 0);
            deliver(work, to, words(asked.kind, u64::from(object)));
            work.next(&[Op::Keep(object)]);
            return Ok(());
        }
        Plan::AskObject(object) => {
            work.next(&[Op::Ask { object, kind: asked.kind, to }]);
            return Ok(());
        }
        Plan::Scalar(step) => converted(ctx, api, step, kind, asked)?,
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Stored, u32) -> Result<(u16, Content<u32>), Stop>)]
fn reached(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, source: Stored, from: u32) -> Result<(u16, Content<u32>), Stop> {
    let own = own(source, from);
    if own.at == 0 { Err(failed(DISP_E_TYPEMISMATCH)) } else { content(ctx, api, own, false) }
}

/// 数か文字列 `content` (種類 `kind`、VT_EMPTY なら中身が無い) を、数か文字列にした VARIANT の四語。
///
/// # 契約
/// - 拒む: [`scalar`] と [`converted`] の拒むもの
/// - 後: [`converted`] @test(sake::guests varnumber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Content<u32>, u16, Asked) -> Result<[u32; 4], Stop>)]
fn plain(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, content: Content<u32>, kind: u16, asked: Asked) -> Result<[u32; 4], Stop> {
    let step = scalar(content, kind, asked).map_err(|refused| refused.stop(api))?;
    converted(ctx, api, step, kind, asked)
}

/// 手順 `step` を行った VARIANT の四語。
///
/// # 契約
/// - 拒む: 既定の値の要る IDispatch は `Unsupported`、[`text`] と [`numbered`] の拒むもの
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varflag::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Scalar<u32>, u16, Asked) -> Result<[u32; 4], Stop>)]
fn converted(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, step: Scalar<u32>, kind: u16, asked: Asked) -> Result<[u32; 4], Stop> {
    match step {
        Scalar::Text(string) => text(ctx, api, string.absent(Absent::Omitted, 0), asked),
        Scalar::Number(content) => numbered(ctx, api, content, kind, asked),
        Scalar::DefaultProperty => Err(unsupported(api, Oleaut32Case::DefaultProperty).into()),
    }
}

/// BSTR `string` を、`asked` の文字列か数にした VARIANT の四語。
///
/// # 契約
/// - 拒む: [`from_text`] の拒むもの。測っていないロケールは `Unsupported`、kome の失敗なら `End`
/// - 後: 文字列は写し、数は読む @test(sake::guests varnumber::the_default_host_matches_windows) @test(sake::guests vartext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32, Asked) -> Result<[u32; 4], Stop>)]
fn text(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, string: u32, asked: Asked) -> Result<[u32; 4], Stop> {
    let contents = bstr::contents(ctx, api, string)?;
    if asked.kind == TEXT {
        return Ok(words(TEXT, u64::from(bstr::made(ctx, api, contents)?)));
    }
    let units: Vec<u16> = contents.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let locale = locale(ctx, api, asked.locale)?;
    if asked.kind == DATE || !number::bare(&units, asked.kind == TRUTH) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    from_text(&units, asked.kind, locale, || this_year(ctx)).map_err(|refused| refused.stop(api))
}

/// 種類 `kind` の数か中身の無い値 `content` を、`asked` の文字列か数にした VARIANT の四語。
///
/// # 契約
/// - 拒む: [`number_of`] と [`spelled`] の拒むもの。測っていないロケールは `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varnumber::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを 0 にした後で止まる
///
/// 篩型で絞らない: 種類はどの値でも (決まった表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Content<u32>, u16, Asked) -> Result<[u32; 4], Stop>)]
fn numbered(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, content: Content<u32>, kind: u16, asked: Asked) -> Result<[u32; 4], Stop> {
    let made = match number_of(content, asked.kind).map_err(|refused| refused.stop(api))? {
        Number::Words(made) => return Ok(made),
        Number::EmptyText => Vec::new(),
        Number::Spell(amount) => {
            ctx.set_last_error(WinError::SUCCESS)?;
            let locale = locale(ctx, api, asked.locale)?;
            let text = spelled(&amount, kind, asked, locale).map_err(|refused| refused.stop(api))?;
            text.encode_utf16().flat_map(u16::to_le_bytes).collect()
        }
    };
    Ok(words(TEXT, u64::from(bstr::made(ctx, api, made)?)))
}

/// 変換に使うロケール。
///
/// # 契約
/// - 拒む: 測っていないロケールは `Unsupported`
/// - 後: 既定は、コードページが日本語なら日本語、西欧なら英語 @test(sake::guests varflag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
pub(crate) fn locale(ctx: &Ctx<'_, '_, Oleaut32>, api: &'static str, id: u32) -> Result<Locale, End> {
    let default = match ctx.core().code_page {
        CodePage::Japanese => Locale::Japanese,
        CodePage::Western => Locale::English,
    };
    Locale::of(id, default).ok_or(unsupported(api, Oleaut32Case::ChangeLocale))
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
    let (year, _, _) = sake::win::kernel32::clock::today(ctx.env());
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
pub(crate) fn given(work: &mut Errand, to: u32, kind: u16, object: u32) {
    deliver(work, to, words(kind, u64::from(object)));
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, Flags, ValueType)) -> Result<Reply, End>)]
fn variant_change_type(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from, flags, kind): (Va, Va, Flags, ValueType)) -> Result<Reply, End> {
    changed(ctx, Called::VariantChangeType, (to.get(), from.get()), (0, flags.0, kind.0))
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, (Va, Va, LocaleId, Flags, ValueType)) -> Result<Reply, End>)]
fn variant_change_type_ex(ctx: &mut Ctx<'_, '_, Oleaut32>, (to, from, locale, flags, kind): (Va, Va, LocaleId, Flags, ValueType)) -> Result<Reply, End> {
    changed(ctx, Called::VariantChangeTypeEx, (to.get(), from.get()), (locale.0, flags.0, kind.0))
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
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Called, (u32, u32), (u32, u32, u32)) -> Result<Reply, End>)]
fn changed(ctx: &mut Ctx<'_, '_, Oleaut32>, api: Called, (to, from): (u32, u32), (locale, flags, kind): (u32, u32, u32)) -> Result<Reply, End> {
    let short = |word: u32| {
        let [a, b, ..] = word.to_le_bytes();
        u16::from_le_bytes([a, b])
    };
    let mut work = Errand::new(api);
    let first = change(ctx, &mut work, to, from, Asked { kind: short(kind), flags: short(flags), locale });
    start(ctx, work, first)
}
