//! D3D12CreateDevice: 渡されたアダプターへの問い合わせと、装置の作成。
//!
//! アダプターはゲストの書いたオブジェクトかもしれないので、身元は COM の方法を呼んで聞く。呼ぶ順は Windows と同じで
//! (guest/d3d12given.golden)、次に何を呼ぶかは、ゲストに触れない関数 [`Step::next`] が決める。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::adapters::{DisplayAdapter, Luid};
use sake_d3d12_core::device::{Answer, Closed, Method, Next, Reach, Step, closed, reach};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, FeatureLevel};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf;
use sake_save::Save;

use super::D3d12;
use super::api::E_INVALIDARG;
use super::cases::D3d12Case;
use super::device::wanted;
use super::object::{Kind, create, drop_one, hand, owner};

/// 台帳の名前。
const API: &str = "D3D12CreateDevice";
/// DXGI_ERROR_UNSUPPORTED。
const DXGI_ERROR_UNSUPPORTED: u32 = 0x887A_0004;
/// DXGI_ERROR_DEVICE_RESET。
pub(super) const DXGI_ERROR_DEVICE_RESET: u32 = 0x887A_0007;
/// DXGI_ADAPTER_DESC のバイト数。
const DESCRIPTION_LEN: usize = 0x124;

/// 装置の作成の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Request {
    /// 頼まれた最低の水準。
    #[save(1)]
    level: u32,
    /// IID の番地。
    #[save(2)]
    iid: u32,
    /// 出力先の番地。
    #[save(3)]
    out: u32,
}

/// アダプターに聞いている途中の作成。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Opening {
    /// 渡されたアダプター。
    #[save(1)]
    adapter: u32,
    /// 頼み。
    #[save(2)]
    request: Request,
    /// 今呼んでいるもの。
    #[save(3)]
    step: Step<DisplayAdapter>,
}

/// D3D12CreateDevice — アダプターの装置を作るか、そのアダプターの生きている装置を返す。
///
/// # 契約
/// - 拒む: アダプターが測っていない答え方をすれば `End`。アダプター・IID を読めないか出力先に書けなければ access violation
/// - 後: 水準でない番号はアダプターに触れず E_INVALIDARG。NULL のアダプターは [`DisplayAdapter::Screen`]。他は [`Step`] の順に聞き、DXGI のアダプターでなければ E_INVALIDARG、機械に無ければ DXGI_ERROR_UNSUPPORTED、あれば [`open`] の答え @test(sake::guests d3d12given::the_default_host_matches_windows) @test(sake::guests d3d12dev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject, FeatureLevel, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, D3d12>, (adapter, level, iid, out): (ComObject, FeatureLevel, Va, Va)) -> Result<Reply, End> {
    if reach(level.0) == Reach::Unknown {
        return refuse(ctx, out, E_INVALIDARG);
    }
    let request = Request { level: level.0, iid: iid.get(), out: out.get() };
    if adapter.0 == 0 {
        return open(ctx, DisplayAdapter::Screen, request);
    }
    ask(ctx, Opening { adapter: adapter.0, request, step: Step::Adapter })
}

/// `opening` の今の問い合わせを、アダプターに頼む。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: 戻ったら [`returned`] を続ける呼び出し @test(sake::guests d3d12given::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めるかを確かめる)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Opening) -> Result<Reply, End>)]
fn ask(ctx: &mut Ctx<'_, '_, D3d12>, opening: Opening) -> Result<Reply, End> {
    let (object, method) = opening.step.call(opening.adapter);
    let (slot, rest) = match method {
        Method::Query(iid) => (0, vec![Arg::Block(iid.to_vec()), Arg::Block(vec![0; 4])]),
        Method::Release => (2, Vec::new()),
        Method::Describe => (8, vec![Arg::Block(vec![0; DESCRIPTION_LEN])]),
    };
    let target = match ctx.method_at(object, slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let mut args = vec![Arg::Value(object)];
    args.extend(rest);
    Ok(leaf::call(ctx, target, args, &opening))
}

/// 方法 `method` の結果 `result` と、読み戻した中身 `contents` の読み方。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていなければ内部の不変条件の違反
/// - 後: 失敗の HRESULT は [`Answer::Failed`]、照会は出力先の語、説明は終わりの LUID @test(sake::guests d3d12given::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値はどの値でも (読むだけ)
fn answered(method: Method, result: u32, contents: &[Vec<u8>]) -> Result<Answer<DisplayAdapter>, End> {
    let lost = || sake::win::state("アダプターに渡した中身が戻っていない");
    let refused = result.cast_signed() < 0;
    match method {
        Method::Release => Ok(Answer::Released),
        Method::Query(_) | Method::Describe if refused => Ok(Answer::Failed),
        Method::Query(_) => contents.last().and_then(|out| out.last_chunk()).map(|out| Answer::Pointer(u32::from_le_bytes(*out))).ok_or_else(lost),
        Method::Describe => contents.last().and_then(|out| out.last_chunk()).map(|luid| Answer::Described(DisplayAdapter::with_luid(Luid::new(*luid)))).ok_or_else(lost),
    }
}

/// アダプターの方法が `result` で戻った、`opening` の続き。
///
/// # 契約
/// - 拒む: 測っていない答え方なら `End`
/// - 後: 次の問い合わせか、[`create_device`] の答え @test(sake::guests d3d12given::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: 値はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Opening, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D3d12>, opening: Opening, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let Opening { adapter, request, step } = opening;
    let (_, method) = step.call(adapter);
    match step.next(answered(method, result, contents)?) {
        Next::Call(step) => ask(ctx, Opening { step, ..opening }),
        Next::NotAdapter => refuse(ctx, Va::new(request.out), E_INVALIDARG),
        Next::Found(Some(found)) => open(ctx, found, request),
        Next::Found(None) => refuse(ctx, Va::new(request.out), DXGI_ERROR_UNSUPPORTED),
        Next::Unmeasured => Err(unsupported(API, D3d12Case::AdapterAnswer)),
    }
}

/// 出力先 `out` があれば NULL を書いて、失敗 `result` を返す。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: 失敗の HRESULT @test(sake::guests d3d12given::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Va, u32) -> Result<Reply, End>)]
fn fail(ctx: &mut Ctx<'_, '_, D3d12>, out: Va, result: u32) -> Result<Reply, End> {
    if out.get() != 0
        && let Err(reply) = ctx.write_or_raise(out, &[0; 4])?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(result))
}

/// 機械のアダプターに届く前に断る。
///
/// # 契約
/// - 拒む: 出力先に書けなければ access violation
/// - 後: [`fail`] の答え。最後のエラーは、プロセスで始めての D3D12CreateDevice なら 0、他は ERROR_FILE_NOT_FOUND @test(sake::guests d3d12given::the_default_host_matches_windows) @test(sake::guests d3d12rest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Va, u32) -> Result<Reply, End>)]
fn refuse(ctx: &mut Ctx<'_, '_, D3d12>, out: Va, result: u32) -> Result<Reply, End> {
    let visited = core::mem::replace(&mut ctx.dll_mut().visited, true);
    ctx.set_last_error(if visited { WinError::FILE_NOT_FOUND } else { WinError::SUCCESS })?;
    fail(ctx, out, result)
}

/// 機械のアダプター `adapter` の装置を、作るか返す。
///
/// # 契約
/// - 拒む: IID を読めないか出力先に書けなければ access violation
/// - 後: アダプターの生きている装置が外れていれば DXGI_ERROR_DEVICE_RESET、届かない水準は DXGI_ERROR_UNSUPPORTED で、出力先があれば NULL。NULL の出力先は IID を見ずに S_FALSE。装置が生きていれば同じ装置の参照を増やす。答えない IID は NULL と E_NOINTERFACE。最後のエラーは、このアダプターの装置が生きていれば ERROR_FILE_NOT_FOUND、他は 0 で、作った装置がすぐ消えれば [`drop_one`] のもの @test(sake::guests d3d12given::the_default_host_matches_windows) @test(sake::guests d3d12rest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読み書きできるかを確かめる)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, DisplayAdapter, Request) -> Result<Reply, End>)]
fn open(ctx: &mut Ctx<'_, '_, D3d12>, adapter: DisplayAdapter, request: Request) -> Result<Reply, End> {
    let (iid, out) = (Va::new(request.iid), Va::new(request.out));
    ctx.dll_mut().visited = true;
    let alive = ctx.dll().device(adapter);
    ctx.set_last_error(if alive.is_some() { WinError::FILE_NOT_FOUND } else { WinError::SUCCESS })?;
    let removed = match alive {
        Some(first) => owner(ctx, API, first)?.1.removed,
        None => false,
    };
    match closed(removed, request.level) {
        Some(Closed::Reset) => return fail(ctx, out, DXGI_ERROR_DEVICE_RESET),
        Some(Closed::Beyond) => return fail(ctx, out, DXGI_ERROR_UNSUPPORTED),
        None => {}
    }
    let wanted = match wanted(ctx, iid, out)? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    if let Some(first) = alive {
        let (_, object) = owner(ctx, API, first)?;
        return hand(ctx, first, &object, &wanted, out);
    }
    let first = create(ctx, Kind::Device, None)?;
    *ctx.dll_mut().device_mut(adapter) = Some(first);
    let (_, object) = owner(ctx, API, first)?;
    let reply = hand(ctx, first, &object, &wanted, out)?;
    drop_one(ctx, first)?;
    Ok(reply)
}
