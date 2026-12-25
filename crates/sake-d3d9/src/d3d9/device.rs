//! IDirect3DDevice9: 作ること、作ったときの値を返す方法、裏の面・深度の面。
//!
//! 実機 (guest/d3d9init.golden): 窓の装置は裏の面の大きさ 0 を描く窓のクライアント領域、形式 0 を今の表示の形式、数 0 を 1 とし、
//! 決めた値を D3DPRESENT_PARAMETERS に書き戻す。D3DCAPS9 は振る舞いの旗で変わる ([`super::adapter::device_caps`])。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::{Bool32, ComObject, Flags, Index, ValueType};
use sake::win::args::Hwnd;
use std::collections::BTreeMap;

use super::adapter::{DISPLAY_MODE, device_caps};
use super::chain::{build_chain, hand_made, settle};
use super::object::counts::{give, pin, retain};
use super::depth::automatic_depth;
use super::gamma::first_ramp;
use super::image::{get_words, put_words};
use super::object::Kind;
use super::settle::{FLIP, Present};
use super::state::State;
use super::{D3D_OK, D3d9, INVALIDCALL, NOTFOUND};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d9::cases::D3d9Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// D3DUSAGE_RENDERTARGET。
pub(super) const USAGE_RENDERTARGET: u32 = 1;
/// D3DCREATE_FPU_PRESERVE。
const FPU_PRESERVE: u32 = 2;
/// D3DCREATE_HARDWARE_VERTEXPROCESSING。
const HARDWARE_VERTICES: u32 = 0x40;
/// 一度に描ける先の数 (D3DCAPS9 の NumSimultaneousRTs)。
pub(super) const TARGETS: u32 = 4;
/// 1.0 のビット。
pub(super) const ONE: u32 = 0x3F80_0000;

/// IDirect3DDevice9 の状態。
#[derive(Debug, Save)]
pub(super) struct Device {
    /// 作った IDirect3D9 のオブジェクト。
    #[save(1)]
    pub(super) factory: u32,
    /// D3DDEVICE_CREATION_PARAMETERS (アダプター、装置の種類、窓、振る舞いの旗)。
    #[save(2)]
    creation: [u32; 4],
    /// 0 番のスワップチェーンのオブジェクト。
    #[save(3)]
    pub(super) chain: u32,
    /// 据えた深度の面のオブジェクト。
    #[save(4)]
    pub(super) depth: Option<u32>,
    /// 描く先の面のオブジェクト。
    #[save(5)]
    pub(super) target: u32,
    /// D3DCLIPSTATUS9。
    #[save(6)]
    pub(super) clip_status: [u32; 2],
    /// 据えたパレットの色 (番号から)。
    #[save(7)]
    pub(super) palettes: BTreeMap<u32, Box<[u32; 256]>>,
    /// D3DGAMMARAMP。
    #[save(8)]
    pub(super) gamma: Box<[u32]>,
    /// SetFVF の形ごとの、同じ並びの宣言のオブジェクト。
    #[save(9)]
    pub(super) implied: BTreeMap<u32, u32>,
    /// 開いている、隠れた面を数えるクエリのオブジェクトと、開いてから描いた画素の数。
    #[save(10)]
    pub(super) counting: BTreeMap<u32, u64>,
    /// 描画の状態と据えた資源と場面。
    #[save(11)]
    pub(super) state: State,
}

impl Device {
    /// 装置の留めている全てのオブジェクト (同じものが二度現れることがある)。
    pub(super) fn pinned(&self) -> Vec<u32> {
        let mut found = self.state.held();
        found.push(self.chain);
        found.extend(self.depth);
        found.push(self.target);
        found.extend(self.implied.values());
        found
    }

    /// 頂点の計算が GPU だけの装置であることを確かめる。
    ///
    /// # 契約
    /// - 拒む: D3DCREATE_HARDWARE_VERTEXPROCESSING の無い振る舞いの旗なら `api` の `End`
    /// - 後: 頂点の計算を CPU へ替えられない装置 @test(sake::guests d3d9param::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 旗はどの値でも (一つのビットを見る)
    pub(super) fn hardware_vertices(&self, api: &'static str) -> Result<(), End> {
        let [_, _, _, behavior] = self.creation;
        if behavior & HARDWARE_VERTICES != 0 { Ok(()) } else { Err(unsupported(api, D3d9Case::DeviceBehavior)) }
    }
}

/// D3DPRESENT_INTERVAL_ONE。
const INTERVAL_ONE: u32 = 1;

/// IDirect3D9::CreateDevice。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、既定のアダプターの HAL でない装置、測っていない振る舞いの旗か D3DPRESENT_PARAMETERS、無い窓、書けない出力先、尽きた資源なら `End`
/// - 後: 決めた D3DPRESENT_PARAMETERS を書き戻し、参照 1 の新しい装置。IDirect3D9 の参照は一つ増え、最後のエラーはプロセスで最初の装置か、間隔が D3DPRESENT_INTERVAL_ONE の装置なら 0、他は ERROR_ACCESS_DENIED、D3DCREATE_FPU_PRESERVE が無ければ x87 の計算は単精度 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, ValueType, Hwnd, Flags, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, kind, focus, behavior, present, out): (ComObject, Index, ValueType, Hwnd, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::CreateDevice";
    ctx.dll().factory(API, this.0)?;
    if (adapter.0, kind.0) != (0, 1) {
        return Err(unsupported(API, D3d9Case::DeviceType));
    }
    device_caps(behavior.0).ok_or(unsupported(API, D3d9Case::DeviceBehavior))?;
    let asked = Present::from_words(get_words(ctx, API, present.get())?).filter(|asked| asked.swap != FLIP).ok_or(unsupported(API, D3d9Case::PresentParameters))?;
    // 描く窓を渡さなければ、焦点の窓に描く。
    let (window, settled) = settle(ctx, API, asked, focus.0)?;
    let made = ctx.com_object(&super::vtables::IDIRECT3DDEVICE9)?;
    let chain = build_chain(ctx, API, made, settled.onto(window))?;
    let first = ctx.dll().chain(API, chain)?.backs.first;
    let depth = automatic_depth(ctx, made, settled)?;
    let state = State::new(depth.is_some(), settled.width, settled.height);
    let device = Device { factory: this.0, creation: [adapter.0, kind.0, focus.0, behavior.0], chain, depth, target: first, clip_status: [0, u32::MAX], palettes: BTreeMap::new(), gamma: first_ramp(), implied: BTreeMap::new(), counting: BTreeMap::new(), state };
    let kept = device.pinned();
    ctx.dll_mut().adopt(made, 1, Kind::Device(Box::new(device)));
    for object in kept {
        pin(ctx.dll_mut(), API, object)?;
    }
    retain(ctx.dll_mut(), API, this.0)?;
    if behavior.0 & FPU_PRESERVE == 0 {
        super::needs::single_precision(ctx)?;
    }
    let again = std::mem::replace(&mut ctx.dll_mut().device_made, true);
    ctx.set_last_error(if again && settled.interval != INTERVAL_ONE { WinError::ACCESS_DENIED } else { WinError::SUCCESS })?;
    hand_made(ctx, API, (present, &settled), (out, made))
}

/// IDirect3DDevice9::TestCooperativeLevel — 窓の装置は失われない。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: D3D_OK @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn test_cooperative_level(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice9::TestCooperativeLevel", this.0)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::ShowCursor — 印の絵を決めていない装置の印は、いつも隠れている。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 前に見えていたかの 0 @test(sake::guests d3d9copy::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Bool32)) -> Result<Reply, End>)]
pub(super) fn show_cursor(ctx: &mut Ctx<'_, '_, D3d9>, (this, _show): (ComObject, Bool32)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice9::ShowCursor", this.0)?;
    Ok(Reply::Return(0))
}

/// IDirect3DDevice9::SetDialogBoxMode — 窓の装置の画面には GDI のダイアログがいつも出るので、答えだけが変わる。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: [`dialog_answer`] の答え。最後のエラーは変わらない @test(sake::guests d3d9pal::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_dialog_box_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this, _): (ComObject, Bool32)) -> Result<Reply, End> {
    Ok(Reply::Return(dialog_answer(ctx.dll().device("IDirect3DDevice9::SetDialogBoxMode", this.0)?.state.scene)))
}

/// 場面の中 (`scene`) か外での SetDialogBoxMode の答え。裏の面の形式・表への出し方・Lock できる旗には依らない。
///
/// # 契約
/// - 後: 場面の中なら INVALIDCALL、外なら D3D_OK @kani(d3d9_dialog_answers) @test(sake::guests d3d9pal::the_default_host_matches_windows)
#[flux_rs::spec(fn(bool) -> u32{v: v == 0 || v == 0x8876086C})]
pub(super) const fn dialog_answer(scene: bool) -> u32 {
    if scene { INVALIDCALL } else { D3D_OK }
}

/// IDirect3DDevice9::GetDirect3D。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 作った IDirect3D9 を書き、その参照が一つ増える @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_direct3d(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetDirect3D";
    let factory = ctx.dll().device(API, this.0)?.factory;
    give(ctx, API, factory, out.get())
}

/// IDirect3DDevice9::GetDeviceCaps。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: `out` に振る舞いの旗ごとの D3DCAPS9 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_device_caps(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetDeviceCaps";
    let [_, _, _, behavior] = ctx.dll().device(API, this.0)?.creation;
    let caps = device_caps(behavior).ok_or(unsupported(API, D3d9Case::DeviceBehavior))?;
    put_words(ctx, API, out.get(), &caps)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetDisplayMode。
///
/// # 契約
/// - 拒む: 装置でない、0 番でないスワップチェーン、書けない出力先なら `End`
/// - 後: `out` に今の表示モード @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_display_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this, chain, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetDisplayMode";
    ctx.dll().device(API, this.0)?;
    if chain.0 != 0 {
        return Err(unsupported(API, D3d9Case::BackBufferIndex));
    }
    put_words(ctx, API, out.get(), &DISPLAY_MODE)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetCreationParameters。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: `out` に CreateDevice のアダプター・装置の種類・窓・振る舞いの旗 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_creation_parameters(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetCreationParameters";
    let creation = ctx.dll().device(API, this.0)?.creation;
    put_words(ctx, API, out.get(), &creation)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetNumberOfSwapChains — 装置と共に作った一つ。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 1 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_number_of_swap_chains(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice9::GetNumberOfSwapChains", this.0)?;
    Ok(Reply::Return(1))
}

/// IDirect3DDevice9::GetRenderTarget。
///
/// 実機 (guest/d3d9init.golden) は描く先の後に深度の面を並べて持ち、4 番は深度の面を返す。
///
/// # 契約
/// - 拒む: 装置でない、測っていない番号、書けない出力先なら `End`
/// - 後: 0 番なら描く先、4 番なら深度の面を書いてその参照が一つ増え、1 番から 3 番までは NULL を書いて NOTFOUND @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn get_render_target(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetRenderTarget";
    let device = ctx.dll().device(API, this.0)?;
    match (index.0, device.depth) {
        (0, _) => {
            let target = device.target;
            give(ctx, API, target, out.get())
        }
        (TARGETS, Some(depth)) => give(ctx, API, depth, out.get()),
        (1..TARGETS, _) => {
            put_words(ctx, API, out.get(), &[0])?;
            Ok(Reply::Return(NOTFOUND))
        }
        (TARGETS.., _) => Err(unsupported(API, D3d9Case::TargetIndex)),
    }
}
