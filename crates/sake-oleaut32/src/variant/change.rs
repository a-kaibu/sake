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

use sake::win::api::{Api, api, unsupported};
use sake_oleaut32_core::cases::Oleaut32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::run::CodePage;
use crate::Oleaut32;
use crate::answer::{DISP_E_BADVARTYPE, DISP_E_TYPEMISMATCH, Stop, failed};
use crate::bstr;
use crate::safearray::{bytes, copy};
use crate::work::{Op, Errand};
use crate::needs::guest;
use crate::answer::lift;
use sake::win::step::ended;
use sake_oleaut32_core::safearray::Fail;
use sake_oleaut32_core::variant::{self as value, Stored};
use sake::guest::Va;

use sake_oleaut32_core::kind::held;

pub(crate) mod compare;
use sake_num::{Absent, OrAbsent};
use sake_oleaut32_core::change::{Asked, BYREF, BYTES, Content, DISPATCH, EMPTY, ERROR, MEASURED, NULL, Plan, Scalar, TEXT, TRUTH, UNKNOWN, ARRAY, amount, plan, spelled, words};
use sake_variant::amount::Kind;
use sake_variant::locale::Locale;
use sake_variant::Refused;

mod api;
use api::{variant_change_type, variant_change_type_ex};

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
        match value::refused(self) {
            Fail::Code(code) => failed(code),
            Fail::Halt(halt) => Stop::End(ended(api, halt)),
        }
    }
}

/// 書き終えた答えを行き先へ置く手順を積む。
///
/// # 契約
/// - 後: 行き先を空にしてから、VARIANT の四語 `words` を書く @test(sake::guests varflag::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Errand, u32, [u32; 4]))]
fn deliver(work: &mut Errand, to: u32, words: [u32; 4]) {
    work.next(&[Op::Clear { at: to, quiet: false }, Op::Store { to, words }]);
}

/// 番地 `from` の VARIANT を、種類 `asked` にして番地 `to` へ書く手順を積む。
///
/// # 契約
/// - 拒む: 規則はこのファイルの先頭。測っていない旗とロケールは `Unsupported`、kome の失敗なら `End`
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varflag::the_default_host_matches_windows) @test(sake::guests varnumber::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx, work — 最後のエラーを 0 にした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &mut Errand, u32, u32, Asked) -> Result<(), Stop>)]
fn change(ctx: &mut Ctx<'_, '_, Oleaut32>, work: &mut Errand, to: u32, from: u32, asked: Asked) -> Result<(), Stop> {
    let api = work.api();
    if asked.flags & !MEASURED != 0 {
        return Err(unsupported(api, Oleaut32Case::ChangeFlags).into());
    }
    let source = stored(ctx, from)?;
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
            words(BYTES, u64::from(bytes::make(ctx, &contents)?))
        }
        Plan::CopyBytes(array) => words(BYTES, u64::from(copy::plain(ctx, api, array)?)),
        Plan::TextOfBytes(array) => {
            let contents = bytes::contents(ctx, array)?;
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

/// 番地 `at` の VARIANT ([`Stored::read`])。
///
/// # 契約
/// - 後: 種類と中身 @test(sake::guests varhold::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Stored, Stop>)]
pub(crate) fn stored(ctx: &mut Ctx<'_, '_, Oleaut32>, at: u32) -> Result<Stored, Stop> {
    let read = Stored::read(&mut guest(ctx), Va::new(at));
    lift(ctx, "VARIANT", read.map_err(Fail::Halt))
}

/// 番地 `from` の VARIANT `source` の、参照なら先の、(種類, 中身) ([`value::reached`])。
///
/// # 契約
/// - 後: 参照の先の値 @test(sake::guests varflag::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Stored, u32) -> Result<(u16, Content<u32>), Stop>)]
fn reached(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, source: Stored, from: u32) -> Result<(u16, Content<u32>), Stop> {
    let reached = value::reached(&mut guest(ctx), source, Va::new(from));
    lift(ctx, api, reached)
}

/// 数か文字列 `content` を、数か文字列にした VARIANT の四語 ([`value::plain`])。
///
/// # 契約
/// - 後: 変えた値 @test(sake::guests varnumber::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Content<u32>, u16, Asked) -> Result<[u32; 4], Stop>)]
fn plain(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, content: Content<u32>, kind: u16, asked: Asked) -> Result<[u32; 4], Stop> {
    let done = value::plain(&mut crate::speaking(ctx), content, kind, asked);
    lift(ctx, api, done)
}

/// 手順 `step` を行った VARIANT の四語 ([`value::converted`])。
///
/// # 契約
/// - 後: 変えた値 @test(sake::guests varflag::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Scalar<u32>, u16, Asked) -> Result<[u32; 4], Stop>)]
fn converted(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, step: Scalar<u32>, kind: u16, asked: Asked) -> Result<[u32; 4], Stop> {
    let done = value::converted(&mut crate::speaking(ctx), step, kind, asked);
    lift(ctx, api, done)
}

/// プロセスのコードページのロケール。
///
/// # 契約
/// - 後: 日本語のコードページなら日本語、西欧なら英語 @test(sake::guests varflag::the_default_host_matches_windows)
pub(crate) const fn default_locale(ctx: &Ctx<'_, '_, Oleaut32>) -> Locale {
    match ctx.core().code_page {
        CodePage::Japanese => Locale::Japanese,
        CodePage::Western => Locale::English,
    }
}

/// QueryInterface の答え `object` を、番地 `to` へ種類 `kind` で置く手順を積む。
///
/// # 契約
/// - 後: 行き先を空にしてから書く @test(sake::guests varflag::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Errand, u32, u16, u32))]
pub(crate) fn given(work: &mut Errand, to: u32, kind: u16, object: u32) {
    deliver(work, to, words(kind, u64::from(object)));
}
