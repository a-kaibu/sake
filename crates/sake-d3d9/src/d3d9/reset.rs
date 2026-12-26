//! IDirect3DDevice9::Reset・TestCooperativeLevel と、失われた装置の方法の答え。
//!
//! 規則は [`sake_d3d9_core::d3d9::reset`]。ここは装置の状態を読み、裏の面と深度の面を作り直し、答えを書き戻す。

use kome::ProcessId;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::{Ctx, DllState};
use sake::win::error::WinError;
use sake::win::leaf::Loans;
use sake::win::state;
use sake_d3d9_core::d3d9::reset::{WhileLost, clears_last_error, cooperative_level, failed_words, refuses, used_interval_one, while_lost};

use super::adapter::DISPLAY_MODE;
use super::cases::D3d9Case;
use super::chain::{build_backs, settle};
use super::depth::automatic_depth;
use super::image::{get_or_raise, put_words};
use super::object::counts::{pin, unpin};
use sake_d3d9_core::d3d9::present::{FLIP, Present};
use super::state::State;
use super::{D3D_OK, D3d9, INVALIDCALL};

/// 失われた装置の物の方法 `method` を呼んだときの答え。処理をそのまま動かすなら `None`。
///
/// # 契約
/// - 拒む: 状態を渡されていないか、失われた装置の、振る舞いを測っていない方法なら `End`
/// - 後: 第一引数のオブジェクトの装置が失われていなければ `None`、失われていれば [`while_lost`] の答え @test(sake::guests d3d9reset::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 引数はどの値でも (表を引くだけ)
pub(super) fn gate(loans: &mut Loans<'_>, process: ProcessId, method: &'static str, args: &[u32]) -> Result<Option<u32>, End> {
    let (d3d, _, _) = <D3d9 as DllState>::lend(loans, process).ok_or(state("状態を渡されていない葉の DLL"))?;
    if !args.first().is_some_and(|this| d3d.lost(*this)) {
        return Ok(None);
    }
    match while_lost(method).ok_or(unsupported(method, D3d9Case::DeviceLost))? {
        WhileLost::Runs => Ok(None),
        WhileLost::Answers(answer) => Ok(Some(answer)),
    }
}

/// IDirect3DDevice9::TestCooperativeLevel。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: [`cooperative_level`] の答え @test(sake::guests d3d9init::the_default_host_matches_windows) @test(sake::guests d3d9reset::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn test_cooperative_level(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    let lost = ctx.dll().device("IDirect3DDevice9::TestCooperativeLevel", this.0)?.lost;
    Ok(Reply::Return(cooperative_level(lost)))
}

/// IDirect3DDevice9::Reset。
///
/// # 契約
/// - 拒む: 装置でない、測っていない設定、無い窓、書けない設定、尽きた資源なら `End`
/// - 後: 拒む設定か、参照を持ったままの物があれば、装置は失われて INVALIDCALL で、設定は [`failed_words`] を書き戻す。他は状態・パレット・裏の面・深度の面を作り直し、決めた設定を書き戻して D3D_OK。読めない設定ならアクセス違反の例外 @test(sake::guests d3d9reset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作り直す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn reset(ctx: &mut Ctx<'_, '_, D3d9>, (this, present): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::Reset";
    let device = ctx.dll().device(API, this.0)?;
    let (chain, focus, was_lost, used) = (device.chain, device.focus(), device.lost, device.used_interval_one);
    let words = match get_or_raise(ctx, present.get())? {
        Ok(words) => words,
        Err(raised) => return Ok(raised),
    };
    if refuses(&words) || ctx.dll().blocks_reset(this.0, chain) {
        ctx.dll_mut().device_mut(API, this.0)?.lost = true;
        let [_, _, _, display] = DISPLAY_MODE;
        put_words(ctx, API, present.get(), &failed_words(words, display))?;
        return Ok(Reply::Return(INVALIDCALL));
    }
    let asked = Present::from_words(words).filter(|asked| asked.swap != FLIP).ok_or(unsupported(API, D3d9Case::PresentParameters))?;
    let (window, settled) = settle(ctx, API, asked, focus)?;
    rebuild(ctx, API, (this.0, chain), settled, window)?;
    ctx.dll_mut().device_mut(API, this.0)?.used_interval_one = used_interval_one(used, settled.interval);
    if clears_last_error(was_lost, used, settled.interval) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    put_words(ctx, API, present.get(), &settled.words())?;
    Ok(Reply::Return(D3D_OK))
}

/// 装置 `device` の状態を作ったときに戻し、0 番のスワップチェーン `chain` の裏の面と自動の深度の面を設定 `settled` で作り直す。
/// 前の状態と面の留めは外すので、アプリが手放した DEFAULT の資源と面はここで消える。
///
/// # 契約
/// - 拒む: 装置でない、面を作れない、留めを外せないなら `End`
/// - 後: 何も据えず、パレットの無い、新しい面を描く先にした装置 @test(sake::guests d3d9reset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作り直す途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, (u32, u32), Present, u32) -> Result<(), End>)]
fn rebuild(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, (device, chain): (u32, u32), settled: Present, window: u32) -> Result<(), End> {
    let settled_chain = settled.onto(window);
    let backs = build_backs(ctx, device, chain, settled_chain)?;
    let depth = automatic_depth(ctx, device, settled)?;
    let first = backs.first;
    let made: Vec<u32> = backs.all();
    for surface in made.iter().copied().chain(depth).chain([first]) {
        pin(ctx.dll_mut(), api, surface)?;
    }
    let old_backs = {
        let old = ctx.dll_mut().chain_mut(api, chain)?;
        old.settled = settled_chain;
        std::mem::replace(&mut old.backs, backs).all()
    };
    let kept = ctx.dll_mut().device_mut(api, device)?;
    let old_state = std::mem::replace(&mut kept.state, State::new(depth.is_some(), settled.width, settled.height));
    let old_depth = std::mem::replace(&mut kept.depth, depth);
    let old_target = std::mem::replace(&mut kept.target, first);
    kept.palettes.clear();
    kept.counting.clear();
    kept.clip_status = [0, u32::MAX];
    kept.lost = false;
    for object in old_state.held().into_iter().chain(old_depth).chain([old_target]).chain(old_backs) {
        unpin(ctx, api, object)?;
    }
    Ok(())
}
