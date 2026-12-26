//! IDWriteFactory から IDWriteFactory3 の、テキストの形式・描画の設定・数字の置き換えを作る方法。

use super::api::{E_INVALIDARG, made, thrown, works};
use super::cases::DwriteCase;
use super::first::Work;
use super::collection::system_collection;
use super::held::{kind_at, referenced};
use super::format::{Design, Format};
use sake_dwrite_core::tags::lower;
use super::locale::{Found, native, tagged};
use super::object::{Asked, Kind};
use super::params::{MACHINE, Modes, Params};
use super::{Dwrite, needs, real};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{Bool32, ComObject, EnumNumber, Hmonitor, SingleBits};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// 読む文字列の単位の上限。
const STRING_LIMIT: usize = 0x10_0000;
/// 無効な HMONITOR の失敗 (HRESULT_FROM_WIN32(ERROR_INVALID_MONITOR_HANDLE))。
const BAD_MONITOR: u32 = 0x8007_05B5;

/// `this` が工場であることを確かめ、出力先を NULL にする。
///
/// # 契約
/// - 拒む: `this` が工場でなければ `End`
/// - 後: 出力先が NULL。書けなければ access violation の答え @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Va) -> Result<Result<(), Reply>, End>)]
pub(super) fn begun(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, out: Va) -> Result<Result<(), Reply>, End> {
    let Kind::Factory(_) = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    ctx.write_or_raise(out, &[0; 4])
}

/// 0 で終わる UTF-16 の文字列の引数を読む。
///
/// # 契約
/// - 拒む: 0x100000 単位までに終わらなければ `End`
/// - 後: 終わりの 0 を含めない単位の並び。読めなければ access violation の答え @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, Va) -> Result<Result<Vec<u16>, Reply>, End>)]
pub(super) fn string(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, at: Va) -> Result<Result<Vec<u16>, Reply>, End> {
    let (process, place) = (ctx.process(), ctx.at());
    match abi::read_wide(process, ctx.env(), at, STRING_LIMIT).or_raise(place)? {
        Ok(Some(text)) => Ok(Ok(text.into_units())),
        Ok(None) => Err(unsupported(api, DwriteCase::LongString)),
        Err(reply) => Ok(Err(reply)),
    }
}

/// IDWriteFactory::CreateTextFormat。
///
/// # 契約
/// - 拒む: 工場でないポインタ、ゲストの書体の一覧、終わらない文字列なら `End`。文字列を読めないか出力先に書けなければ access violation
/// - 後: まず出力先を NULL にする。NULL のファミリーか地域、受けない太さ・傾き・幅・大きさ ([`Design::accepted`])、受けない地域の名前 ([`tagged`]) は E_INVALIDARG。成功なら地域の名前の英字を小文字にした新しい形式で、渡された集まりか、無ければ工場のいつもの集まり ([`Asked::USUAL`]) の参照を一つ持つ。値が範囲にある呼び出しは、プロセスで初めてなら最後のエラーを 0 にする @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwlocale::the_default_host_matches_windows) @test(sake::guests dwfirstloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va, ComObject, EnumNumber, EnumNumber, EnumNumber, SingleBits, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_text_format(ctx: &mut Ctx<'_, '_, Dwrite>, (this, family, collection, weight, style, stretch, size, locale, out): (ComObject, Va, ComObject, EnumNumber, EnumNumber, EnumNumber, SingleBits, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFactory::CreateTextFormat";
    if let Err(reply) = begun(ctx, API, this.0, out)? {
        return Ok(reply);
    }
    let design = Design { weight: weight.0, style: style.0, stretch: stretch.0, size: size.0 };
    if family.get() == 0 || locale.get() == 0 || !design.accepted() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if collection.0 != 0 && !matches!(ctx.dll().objects.kind_ref(collection.0), Some(Kind::Collection { .. })) {
        return Err(unsupported(API, DwriteCase::GuestCollection));
    }
    let family = match string(ctx, API, family)? {
        Ok(family) => family,
        Err(reply) => return Ok(reply),
    };
    let mut locale = match string(ctx, API, locale)? {
        Ok(locale) => locale,
        Err(reply) => return Ok(reply),
    };
    works(ctx, Work::Format)?;
    if !tagged(&locale) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    for unit in &mut locale {
        *unit = lower(*unit);
    }
    let collection = if collection.0 == 0 {
        system_collection(ctx, API, this.0, Asked::USUAL)?
    } else {
        referenced(ctx, API, collection.0)?;
        collection.0
    };
    made(ctx, out, Kind::Format(Format::new(collection, family, locale, design)))
}

/// 機械の既定の値の描画の設定を作る。
///
/// # 契約
/// - 拒む: COM の区画を作れなければ `End`。出力先に書けなければ access violation
/// - 後: `work` が初めてなら最後のエラーを 0 にし、既定の値の新しい描画の設定 @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests dwfirstmon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Va, Work) -> Result<Reply, End>)]
fn machine(ctx: &mut Ctx<'_, '_, Dwrite>, out: Va, work: Work) -> Result<Reply, End> {
    works(ctx, work)?;
    made(ctx, out, Kind::Params(MACHINE))
}

/// IDWriteFactory::CreateRenderingParams。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 機械の既定の値の描画の設定。描画の設定を初めて作るなら最後のエラーは 0 @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_rendering_params(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    match begun(ctx, "IDWriteFactory::CreateRenderingParams", this.0, out)? {
        Ok(()) => machine(ctx, out, Work::Params),
        Err(reply) => Ok(reply),
    }
}

/// IDWriteFactory::CreateMonitorRenderingParams。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 画面の HMONITOR か NULL なら、機械の既定の値の描画の設定。画面のものを初めて作るなら最後のエラーは 0。他のハンドルは HRESULT_FROM_WIN32(ERROR_INVALID_MONITOR_HANDLE) で、最後のエラーもその番号 @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests dwfirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Hmonitor, Va)) -> Result<Reply, End>)]
pub(super) fn create_monitor_rendering_params(ctx: &mut Ctx<'_, '_, Dwrite>, (this, monitor, out): (ComObject, Hmonitor, Va)) -> Result<Reply, End> {
    if let Err(reply) = begun(ctx, "IDWriteFactory::CreateMonitorRenderingParams", this.0, out)? {
        return Ok(reply);
    }
    if monitor.0 == 0 {
        machine(ctx, out, Work::Params)
    } else if needs::is_monitor(ctx, monitor.0) {
        machine(ctx, out, Work::Monitor)
    } else {
        ctx.fail(WinError::INVALID_MONITOR_HANDLE, BAD_MONITOR)
    }
}

/// 渡された値の描画の設定を作る。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 受けない値の組 ([`Params::accepted`]) は出力先を NULL にして E_INVALIDARG で、最後のエラーは変えない。他はその値の描画の設定で、描画の設定を初めて作るなら最後のエラーは 0 @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, (u32, Va), Params, Modes) -> Result<Reply, End>)]
fn custom(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, (this, out): (u32, Va), params: Params, modes: Modes) -> Result<Reply, End> {
    if let Err(reply) = begun(ctx, api, this, out)? {
        return Ok(reply);
    }
    if !params.accepted(modes) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    works(ctx, Work::Params)?;
    made(ctx, out, Kind::Params(params))
}

/// IDWriteFactory::CreateCustomRenderingParams。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 灰色のコントラストが 1、合わせ方が既定 (0) の、渡された値の描画の設定。受けない値は E_INVALIDARG @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, SingleBits, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_custom_rendering_params(ctx: &mut Ctx<'_, '_, Dwrite>, (this, gamma, contrast, level, geometry, mode, out): (ComObject, SingleBits, SingleBits, SingleBits, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    custom(ctx, "IDWriteFactory::CreateCustomRenderingParams", (this.0, out), Params { gamma: gamma.0, contrast: contrast.0, gray: real::ONE, level: level.0, geometry: geometry.0, mode: mode.0, fit: 0 }, Modes::Old)
}

/// IDWriteFactory1::CreateCustomRenderingParams。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 合わせ方が既定 (0) の、渡された値の描画の設定。受けない値は E_INVALIDARG @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, EnumNumber, SingleBits, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_custom_rendering_params_1(ctx: &mut Ctx<'_, '_, Dwrite>, (this, gamma, contrast, gray, level, geometry, mode, out): (ComObject, SingleBits, SingleBits, EnumNumber, SingleBits, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    custom(ctx, "IDWriteFactory1::CreateCustomRenderingParams", (this.0, out), Params { gamma: gamma.0, contrast: contrast.0, gray: gray.0, level: level.0, geometry: geometry.0, mode: mode.0, fit: 0 }, Modes::Old)
}

/// IDWriteFactory2::CreateCustomRenderingParams。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 渡された値の描画の設定。受けない値は E_INVALIDARG @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, EnumNumber, SingleBits, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_custom_rendering_params_2(ctx: &mut Ctx<'_, '_, Dwrite>, (this, gamma, contrast, gray, level, geometry, mode, fit, out): (ComObject, SingleBits, SingleBits, EnumNumber, SingleBits, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    custom(ctx, "IDWriteFactory2::CreateCustomRenderingParams", (this.0, out), Params { gamma: gamma.0, contrast: contrast.0, gray: gray.0, level: level.0, geometry: geometry.0, mode: mode.0, fit: fit.0 }, Modes::Old)
}

/// IDWriteFactory3::CreateCustomRenderingParams。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。出力先に書けなければ access violation
/// - 後: 描画の方法を新しい並び (0 から 7) で受けた、渡された値の描画の設定。受けない値は E_INVALIDARG @test(sake::guests dwparams::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, SingleBits, SingleBits, EnumNumber, SingleBits, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End>)]
pub(super) fn create_custom_rendering_params_3(ctx: &mut Ctx<'_, '_, Dwrite>, (this, gamma, contrast, gray, level, geometry, mode, fit, out): (ComObject, SingleBits, SingleBits, EnumNumber, SingleBits, EnumNumber, EnumNumber, EnumNumber, Va)) -> Result<Reply, End> {
    custom(ctx, "IDWriteFactory3::CreateCustomRenderingParams", (this.0, out), Params { gamma: gamma.0, contrast: contrast.0, gray: gray.0, level: level.0, geometry: geometry.0, mode: mode.0, fit: fit.0 }, Modes::New)
}

/// 数字の置き換えの方法 (DWRITE_NUMBER_SUBSTITUTION_METHOD) の、地域の名前の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Method {
    /// 地域の数字の設定に従う (FROM_CULTURE・NATIONAL): 名前を NLS に尋ねる。
    Culture,
    /// 置き換えない (NONE): 名前を見ない。
    Keep,
    /// 前後の文字か伝統の数字に従う (CONTEXTUAL・TRADITIONAL): 名前の形を見て、伝統の数字を知らない言語だけ NLS に尋ねる。
    Script,
}

/// 番号の方法。
///
/// # 契約
/// - 拒む: 4 を超える番号なら `None`
/// - 後: 0 と 3 は `Culture`、2 は `Keep`、1 と 4 は `Script` @kani(dwrite_substitution_methods) @test(sake::guests dwlocale::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (場合を分けるだけ)
pub(super) const fn method_of(number: u32) -> Option<Method> {
    match number {
        0 | 3 => Some(Method::Culture),
        1 | 4 => Some(Method::Script),
        2 => Some(Method::Keep),
        _ => None,
    }
}

/// IDWriteFactory::CreateNumberSubstitution。
///
/// # 契約
/// - 拒む: 工場でないポインタか終わらない文字列なら `End`。名前を読めないか出力先に書けなければ access violation
/// - 後: まず出力先を NULL にする。知らない方法、NLS に無い名前、文脈か伝統の置き換えの受けない形の名前は投げて E_INVALIDARG、置き換えない方法の他の NULL の名前は投げずに E_INVALIDARG。他は新しい数字の置き換え。NLS が名前を短くして受けるか受けなければ、最後のエラーは ERROR_INVALID_PARAMETER (受けずに初めて投げるなら 0) @test(sake::guests dwlocale::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests dwfirst::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, Va, Bool32, Va)) -> Result<Reply, End>)]
pub(super) fn create_number_substitution(ctx: &mut Ctx<'_, '_, Dwrite>, (this, method, locale, _ignore, out): (ComObject, EnumNumber, Va, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFactory::CreateNumberSubstitution";
    if let Err(reply) = begun(ctx, API, this.0, out)? {
        return Ok(reply);
    }
    let Some(method) = method_of(method.0) else { return thrown(ctx) };
    if method == Method::Keep {
        return made(ctx, out, Kind::Substitution);
    }
    if locale.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let name = match string(ctx, API, locale)? {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    if method == Method::Script {
        if !tagged(&name) {
            return thrown(ctx);
        }
        if native(&name) {
            return made(ctx, out, Kind::Substitution);
        }
    }
    match ctx.dll_mut().names.find(&name, needs::is_installed_locale) {
        Found::Exact => made(ctx, out, Kind::Substitution),
        Found::Shortened => {
            ctx.set_last_error(WinError::INVALID_PARAMETER)?;
            made(ctx, out, Kind::Substitution)
        }
        Found::Unknown => {
            ctx.set_last_error(WinError::INVALID_PARAMETER)?;
            thrown(ctx)
        }
    }
}
