//! 工場 (ID2D1Factory) の作り方と方法、全ての物に共通の GetFactory。
//!
//! 作る方法は、誤りのとき出力先に NULL を書く (guest/d2dfact.golden の *=0x8… out= の行)。

use super::D2d1;
use super::figure::Outline;
use super::object::{Body, Group, Object, answering, create, given, hand_over, made, maker, release, stranger};
use super::path::Path;
use super::stroke::{Stroke, acceptable};
use sake::end::{Broken, End};
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{ComObject, DataLength, EnumNumber, ValueType};
use crate::d2d1::cases::D2d1Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use sake_vector::real::Real;
use sake_d2d1_core::Refused;

pub(super) use sake_vector::form::DPI;

/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// D2DERR_WRONG_FACTORY。
pub(super) const WRONG_FACTORY: u32 = 0x8899_0012;
/// 最後の工場の種類 (D2D1_FACTORY_TYPE_MULTI_THREADED)。
const LAST_TYPE: u32 = 1;
/// 最後の調べる度合い (D2D1_DEBUG_LEVEL_INFORMATION)。
const LAST_LEVEL: u32 = 3;
/// 最後の塗り方 (D2D1_FILL_MODE_WINDING)。
const LAST_FILL: u32 = 1;
/// 描画の状態の記述を渡さないときの状態: 滑らかさと印は 0、変換は単位行列。
pub(super) const PLAIN_STATE: [u32; 12] = {
    let one = Real::ONE.bits();
    [0, 0, 0, 0, 0, 0, one, 0, 0, one, 0, 0]
};

/// 工場を作る関数。
pub static APIS: [Api; 1] = [
    api!(D2d1, "D2D1CreateFactory", create_factory, loads Unmeasured),
];

/// 語の並びを数と見る。
///
/// # 契約
/// - 後: どのビットも変えない @kani(d2d_values_are_kept)
///
/// 篩型で絞らない: 語はどの値でも (写すだけ)
pub(super) fn reals<const N: usize>(words: [u32; N]) -> [Real; N] {
    words.map(Real::from_bits)
}

/// 数の並びの語。
///
/// # 契約
/// - 後: [`reals`] の逆 @kani(d2d_values_are_kept)
///
/// 篩型で絞らない: 数はどの値でも (写すだけ)
pub(super) fn raw<const N: usize>(values: [Real; N]) -> [u32; N] {
    values.map(Real::bits)
}

/// 塗り方 `mode` (D2D1_FILL_MODE) を知っているか。
///
/// # 契約
/// - 後: 0 か 1 なら `true` @kani(d2d_group_sources) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
pub(super) const fn known_fill(mode: u32) -> bool {
    mode <= LAST_FILL
}

/// 並びの長さ `len` の語。
pub(super) fn length(len: usize) -> Result<u32, End> {
    u32::try_from(len).map_err(|_| End::Broken(Broken::State("Direct2D の並びが 32 ビットの数より長い")))
}

/// 番地 `addr` からの `count` 個の語。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 読めれば語の並び、触れられない語があれば access violation の答え @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地と数はどの値でも (一語ずつ読み、触れられない所で止まる)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, Va, u32) -> Result<Result<Vec<u32>, Reply>, End>)]
fn words(ctx: &mut Ctx<'_, '_, D2d1>, addr: Va, count: u32) -> Result<Result<Vec<u32>, Reply>, End> {
    let mut found = Vec::new();
    for at in 0..count {
        match ctx.read_or_raise::<u32>(Va::new(addr.get().wrapping_add(at.wrapping_mul(4))))? {
            Ok(word) => found.push(word),
            Err(raised) => return Ok(Err(raised)),
        }
    }
    Ok(Ok(found))
}

/// 作れなかった答え: 出力先 `out` に NULL を書き、`failure` を返す。
///
/// # 契約
/// - 拒む: NULL の出力先は `NullPointer`
/// - 後: 書ければ `failure`、触れられなければ access violation @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, u32) -> Result<Reply, End>)]
pub(super) fn refuse(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, out: Va, failure: u32) -> Result<Reply, End> {
    given(api, &[out])?;
    Ok(ctx.write_or_raise(out, &0_u32.to_le_bytes())?.err().unwrap_or(Reply::Return(failure)))
}

/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT。
const UNSUPPORTED_FORMAT: u32 = 0x8898_2F80;

/// core の判定が作れないと言った理由 `why` で答える。
///
/// # 契約
/// - 拒む: 測っていない組か、`out` が NULL なら `End`
/// - 後: `out` に NULL を書き、理由の HRESULT @test(sake::guests d2dstraight::the_default_host_matches_windows)
/// - 変える: ctx.mem
/// - 失敗: 変えない ctx
///
/// 篩型で絞らない: 番地と理由はどの値でも (訳して書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, Refused) -> Result<Reply, End>)]
pub(super) fn refused(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, out: Va, why: Refused) -> Result<Reply, End> {
    let failure = match why {
        Refused::Argument => E_INVALIDARG,
        Refused::PixelFormat => UNSUPPORTED_FORMAT,
        Refused::Memory => E_OUTOFMEMORY,
        Refused::Unmeasured(what) => return Err(unsupported(api, D2d1Case::from(what))),
    };
    refuse(ctx, api, out, failure)
}

/// 種類 `kind` と度合い `level` の工場を作れるか。
///
/// # 契約
/// - 後: 種類が 0 か 1 で、度合いが 0 から 3 なら `true` @kani(d2d_factory_arguments) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
pub(super) const fn known_factory(kind: u32, level: u32) -> bool {
    kind <= LAST_TYPE && level <= LAST_LEVEL
}

/// 種類 `kind`、度合い `level` の D2D1CreateFactory の後の最後のエラー。`first` はプロセスで最初の失敗か。
///
/// # 契約
/// - 後: 知らない種類と、度合いが 0 の D2D1_FACTORY_TYPE_SINGLE_THREADED は ERROR_FILE_NOT_FOUND、他とプロセスで最初の失敗は 0 @kani(d2d_factory_arguments) @test(sake::guests d2derriid::the_default_host_matches_windows) @test(sake::guests d2derrlevel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
pub(super) const fn error_after_creation(kind: u32, level: u32, first: bool) -> WinError {
    if first || kind == LAST_TYPE || (kind < LAST_TYPE && level != 0) { WinError::SUCCESS } else { WinError::FILE_NOT_FOUND }
}

/// `HRESULT D2D1CreateFactory(D2D1_FACTORY_TYPE type, REFIID riid, const D2D1_FACTORY_OPTIONS *options, void **factory)`。
///
/// # 契約
/// - 拒む: NULL の IID か出力先、測っていない IID なら `End`
/// - 後: 呼ぶたびに新しい工場を作り、IID に答えるポインタを書いて S_OK。知らない種類と度合いは E_INVALIDARG、工場の答えない IID は E_NOINTERFACE で、どちらも NULL を書く。最後のエラーは [`error_after_creation`] @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 工場を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ValueType, Va, Va, Va)) -> Result<Reply, End>)]
fn create_factory(ctx: &mut Ctx<'_, '_, D2d1>, (kind, iid, options, out): (ValueType, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "D2D1CreateFactory";
    given(API, &[iid, out])?;
    let level = if options.get() == 0 {
        0
    } else {
        match ctx.read_or_raise::<u32>(options)? {
            Ok(level) => level,
            Err(raised) => return Ok(raised),
        }
    };
    let iid = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(iid) => iid,
        Err(raised) => return Ok(raised),
    };
    let first = !ctx.dll().refused;
    if !known_factory(kind.0, level) {
        ctx.dll_mut().refused = true;
        ctx.set_last_error(error_after_creation(kind.0, level, first))?;
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    let main = create(ctx, API, Object::Factory)?;
    if let Some(addr) = answering(ctx, API, main, iid)? {
        ctx.set_last_error(error_after_creation(kind.0, level, false))?;
        return Ok(ctx.write_or_raise(out, &addr.to_le_bytes())?.err().unwrap_or(Reply::Return(S_OK)));
    }
    release(ctx, (ComObject(main),))?;
    ctx.dll_mut().refused = true;
    ctx.set_last_error(error_after_creation(kind.0, level, first))?;
    refuse(ctx, API, out, E_NOINTERFACE)
}

/// 方法 `api` を呼んだ `this` が工場であることを確かめる。
pub(super) fn factory(dll: &D2d1, api: &'static str, this: u32) -> Result<(), End> {
    match dll.objects.kind_ref(this) {
        Some(Object::Factory) => Ok(()),
        Some(Object::Made(..) | Object::Sink(_) | Object::Device(_) | Object::Owned(..)) | None => Err(stranger(api)),
    }
}

/// 工場 `this` の物 `body` を作り、ポインタを出力先 `out` に書く。
///
/// # 契約
/// - 拒む: 工場のポインタでなければ `NotObject`、NULL の出力先は `NullPointer`
/// - 後: 書ければ S_OK、触れられなければ access violation @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, Body, Va) -> Result<Reply, End>)]
fn produce(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, this: u32, body: Body, out: Va) -> Result<Reply, End> {
    factory(ctx.dll(), api, this)?;
    given(api, &[out])?;
    let addr = create(ctx, api, Object::Made(this, body))?;
    Ok(ctx.write_or_raise(out, &addr.to_le_bytes())?.err().unwrap_or(Reply::Return(S_OK)))
}

/// 番地 `from` の `N` 個の数を持つ図形を作る。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 数をそのまま持つ図形 (NaN や逆さまの長方形も断らない) @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, (ComObject, Va, Va), fn([Real; N]) -> Body) -> Result<Reply, End>)]
fn shape<const N: usize>(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, (this, from, out): (ComObject, Va, Va), body: fn([Real; N]) -> Body) -> Result<Reply, End>
where
    [u32; N]: sake::win::abi::Layout,
{
    given(api, &[from, out])?;
    match ctx.read_or_raise::<[u32; N]>(from)? {
        Ok(words) => produce(ctx, api, this.0, body(reals(words)), out),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1Factory::ReloadSystemMetrics。
///
/// # 契約
/// - 拒む: 工場のポインタでなければ `End`
/// - 後: S_OK (画面の 1 インチの点の数は変わらない) @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn reload_system_metrics(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    factory(ctx.dll(), "ID2D1Factory2::ReloadSystemMetrics", this.0)?;
    Ok(Reply::Return(S_OK))
}

/// ID2D1Factory::GetDesktopDpi。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の出力先なら `End`
/// - 後: 横と縦の 1 インチの点の数 (96) を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_desktop_dpi(ctx: &mut Ctx<'_, '_, D2d1>, (this, across, down): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::GetDesktopDpi";
    factory(ctx.dll(), API, this.0)?;
    given(API, &[across, down])?;
    for out in [across, down] {
        if let Err(raised) = ctx.write_or_raise(out, &DPI.bits().to_le_bytes())? {
            return Ok(raised);
        }
    }
    Ok(Reply::Return(0))
}

/// ID2D1Factory::CreateRectangleGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 長方形を作って S_OK @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_rectangle_geometry(ctx: &mut Ctx<'_, '_, D2d1>, args: (ComObject, Va, Va)) -> Result<Reply, End> {
    shape(ctx, "ID2D1Factory2::CreateRectangleGeometry", args, Body::Rectangle)
}

/// ID2D1Factory::CreateRoundedRectangleGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 角の丸い長方形を作って S_OK @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_rounded_rectangle_geometry(ctx: &mut Ctx<'_, '_, D2d1>, args: (ComObject, Va, Va)) -> Result<Reply, End> {
    shape(ctx, "ID2D1Factory2::CreateRoundedRectangleGeometry", args, Body::Rounded)
}

/// ID2D1Factory::CreateEllipseGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 楕円を作って S_OK @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_ellipse_geometry(ctx: &mut Ctx<'_, '_, D2d1>, args: (ComObject, Va, Va)) -> Result<Reply, End> {
    shape(ctx, "ID2D1Factory2::CreateEllipseGeometry", args, Body::Ellipse)
}

/// 図形 `geometry` が工場 `this` の物か。
///
/// # 契約
/// - 拒む: 図形のポインタでなければ `NotObject`
/// - 後: 作った工場が `this` なら `true` @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
fn own(dll: &D2d1, api: &'static str, this: u32, geometry: u32) -> Result<bool, End> {
    let (factory, body) = made(dll, api, geometry)?;
    if body.is_geometry() { Ok(factory == this) } else { Err(stranger(api)) }
}

/// ID2D1Factory::CreateGeometryGroup。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の出力先か、図形でないポインタを並べたなら `End`
/// - 後: 並びの順に図形の参照を一つずつ持つ集まりを作って S_OK (空でもよい)。知らない塗り方は E_INVALIDARG、他の工場の図形があれば D2DERR_WRONG_FACTORY で、NULL を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, EnumNumber, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn create_geometry_group(ctx: &mut Ctx<'_, '_, D2d1>, (this, mode, list, count, out): (ComObject, EnumNumber, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateGeometryGroup";
    factory(ctx.dll(), API, this.0)?;
    if !known_fill(mode.0) {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    let sources = match words(ctx, list, count.0)? {
        Ok(sources) => sources,
        Err(raised) => return Ok(raised),
    };
    for source in &sources {
        if !own(ctx.dll(), API, this.0, *source)? {
            return refuse(ctx, API, out, WRONG_FACTORY);
        }
    }
    produce(ctx, API, this.0, Body::Group(Group { mode: mode.0, sources }), out)
}

/// ID2D1Factory::CreateTransformedGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地か、図形でないポインタなら `End`
/// - 後: 元の図形の参照と行列 (どの値でも) を持つ図形を作って S_OK。他の工場の図形なら D2DERR_WRONG_FACTORY で、NULL を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_transformed_geometry(ctx: &mut Ctx<'_, '_, D2d1>, (this, source, matrix, out): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateTransformedGeometry";
    given(API, &[matrix, out])?;
    let matrix = match ctx.read_or_raise::<[u32; 6]>(matrix)? {
        Ok(words) => reals(words),
        Err(raised) => return Ok(raised),
    };
    if !own(ctx.dll(), API, this.0, source.0)? {
        return refuse(ctx, API, out, WRONG_FACTORY);
    }
    produce(ctx, API, this.0, Body::Transformed(source.0, matrix), out)
}

/// ID2D1Factory::CreatePathGeometry。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の出力先なら `End`
/// - 後: まだ開いていない道を作って S_OK @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_path_geometry(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    produce(ctx, "ID2D1Factory2::CreatePathGeometry", this.0, Body::Path(Path::New, Outline::empty()), out)
}

/// ID2D1Factory::CreateStrokeStyle。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の番地なら `End`
/// - 後: 線の書式を作って S_OK。[`acceptable`] でなければ E_INVALIDARG で、NULL を書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn create_stroke_style(ctx: &mut Ctx<'_, '_, D2d1>, (this, properties, dashes, count, out): (ComObject, Va, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateStrokeStyle";
    given(API, &[properties, out])?;
    let properties = match ctx.read_or_raise::<[u32; 7]>(properties)? {
        Ok(properties) => properties,
        Err(raised) => return Ok(raised),
    };
    if !acceptable(properties, dashes.get() != 0, count.0) {
        return refuse(ctx, API, out, E_INVALIDARG);
    }
    match words(ctx, dashes, if dashes.get() == 0 { 0 } else { count.0 })? {
        Ok(custom) => produce(ctx, API, this.0, Body::Stroke(Stroke::new(properties, custom)), out),
        Err(raised) => Ok(raised),
    }
}

/// ID2D1Factory::CreateDrawingStateBlock。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の出力先か、文字の描き方を渡したなら `End`
/// - 後: 記述の値 (どの値でも) を持つ描画の状態を作って S_OK。記述が NULL なら、滑らかさと印が 0 で単位行列 @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_drawing_state_block(ctx: &mut Ctx<'_, '_, D2d1>, (this, description, text, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateDrawingStateBlock";
    if text.get() != 0 {
        return Err(unsupported(API, D2d1Case::TextParams));
    }
    let state = if description.get() == 0 {
        PLAIN_STATE
    } else {
        match ctx.read_or_raise::<[u32; 12]>(description)? {
            Ok(state) => state,
            Err(raised) => return Ok(raised),
        }
    };
    produce(ctx, API, this.0, Body::Block(state), out)
}

/// ID2D1Resource::GetFactory。
///
/// # 契約
/// - 拒む: 工場か描画先の作った物のポインタでないか、NULL の出力先なら `End`
/// - 後: 作った工場の参照を一つ増やしてポインタを書く @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_factory(ctx: &mut Ctx<'_, '_, D2d1>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Resource::GetFactory";
    given(API, &[out])?;
    let factory = maker(ctx.dll(), API, this.0)?;
    hand_over(ctx, API, factory, out, Reply::Return(0))
}

/// 番地 `out` へ語の並び `values` を書く、戻り値の無い方法の答え。
///
/// # 契約
/// - 拒む: NULL の出力先は `NullPointer`
/// - 後: 書ければ戻り、触れられなければ access violation @test(sake::guests d2dfact::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, &[u32]) -> Result<Reply, End>)]
pub(super) fn answer(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, out: Va, values: &[u32]) -> Result<Reply, End> {
    if values.is_empty() {
        return Ok(Reply::Return(0));
    }
    given(api, &[out])?;
    Ok(ctx.write_or_raise(out, &le_bytes(values))?.err().unwrap_or(Reply::Return(0)))
}
