//! IDirect3DDevice8: 作ることと、作ったときの値を返す方法。
//!
//! 実機 (guest/d3d8init.golden): 窓の装置は大きさ 0 を描く窓のクライアント領域にするが、書き戻すのは裏の面の数だけ。D3DCAPS8 は振る舞いの
//! 旗で変わる ([`super::adapter::device_caps`])。x87 の精度は D3DCREATE_FPU_PRESERVE が無ければ単精度になり、装置を消しても戻らない。

use sake_save::Save;
use sake::guest::Va;
use sake::win::args::{ComObject, Flags, Index, ValueType};
use sake::win::args::Hwnd;
use std::collections::BTreeMap;

use super::screen::display_mode;
use super::screen::{self, Change, Finish};
use super::adapter::{device_caps};
use super::block::Block;
use super::chain::{Chain, build, build_depth, put_count, put_format, refuse};
use super::image::{get_words, put_words};
use super::object::{Kind, new_object, pin};
use super::resource::give;
use super::settle::{Behavior, Frame, PRESENT, Purpose, SOFTWARE, Verdict, behavior, settle};
use super::shader::VertexShader;
use super::state::{Key, ONE, State, Values};
use super::{D3D_OK, D3d8, INVALIDCALL};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3d8::cases::D3d8Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake_user32::cursor::Hcursor;

/// D3DCREATE_FPU_PRESERVE。
pub(super) const FPU_PRESERVE: u32 = 2;
/// 測った振る舞いの旗 (D3DCREATE_FPU_PRESERVE・D3DCREATE_MULTITHREADED・頂点の処理・D3DCREATE_DISABLE_DRIVER_MANAGEMENT)。
const BEHAVIORS: u32 = 0x1F6;
/// D3DRS_ZENABLE。
const ZENABLE: u32 = 7;
/// D3DRS_SOFTWAREVERTEXPROCESSING。
pub(super) const SOFTWARE_VERTICES: u32 = 153;
/// GetClipStatus の初めの値。
const CLIP_STATUS: [u32; 2] = [0, 0xFFFF_FFFF];

/// 装置の状態。
#[derive(Debug, Default, Save)]
pub(super) struct Device {
    /// 作った IDirect3D8。
    #[save(1)]
    factory: u32,
    /// D3DDEVICE_CREATION_PARAMETERS (アダプター・種類・窓・振る舞い)。
    #[save(2)]
    pub(super) creation: [u32; 4],
    /// 裏の面の並び。
    #[save(3)]
    pub(super) chain: Chain,
    /// 自動の深度の面。
    #[save(4)]
    pub(super) auto_depth: Option<u32>,
    /// 描く先。
    #[save(5)]
    pub(super) target: u32,
    /// 据えている深度の面。
    #[save(6)]
    pub(super) depth: Option<u32>,
    /// 番号のある状態。
    #[save(7)]
    pub(super) state: State,
    /// 状態の塊。
    #[save(8)]
    pub(super) blocks: BTreeMap<u32, Block>,
    /// 頂点シェーダー。
    #[save(9)]
    pub(super) vertex_shaders: BTreeMap<u32, VertexShader>,
    /// 画素シェーダーのコード。
    #[save(10)]
    pub(super) pixel_shaders: BTreeMap<u32, Vec<u32>>,
    /// パレット。
    #[save(11)]
    pub(super) palettes: BTreeMap<u32, Vec<u32>>,
    /// D3DCLIPSTATUS8。
    #[save(12)]
    pub(super) clip_status: [u32; 2],
    /// 据えた D3DGAMMARAMP。
    #[save(13)]
    pub(super) gamma: Option<Vec<u8>>,
    /// 描いている間か (BeginScene から EndScene まで)。
    #[save(14)]
    pub(super) drawing: bool,
    /// Reset に失敗して、まだ成功していないか。
    #[save(15)]
    pub(super) lost: bool,
    /// 装置のマウスの印。
    #[save(16)]
    pub(super) cursor: Option<Hcursor>,
}

impl Device {
    /// 工場 `factory` が `creation` の頼みで作る、まだ面の無い装置。
    ///
    /// # 契約
    /// - 後: 工場と作成の語の他は初めの値 @test(sake::guests d3d8init::the_default_host_matches_windows)
    pub(super) fn of(factory: u32, creation: [u32; 4]) -> Device {
        Device { factory, creation, ..Device::default() }
    }
}

/// 装置 `this` に、頼み `frame` の裏の面と深度の面を作って据え、状態を `kept` の他は初めの値にする。
///
/// # 契約
/// - 前: 装置の面は無く、値の持つ物の留めは外してある @caller
/// - 拒む: 窓が無い、クライアント領域が空、尽きた資源なら `api` の `End`
/// - 後: 初めの裏の面が描く先、自動の深度の面が深度の面で、ビューポートは全体。D3DRS_ZENABLE は深度の面のあるとき、D3DRS_SOFTWAREVERTEXPROCESSING はソフトウェアの処理のとき 1 @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8state::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中の面まで作って止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, Frame, Values) -> Result<(), End>)]
pub(super) fn equip(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, this: u32, frame: Frame, kept: Values) -> Result<(), End> {
    let [_, _, focus, flags] = ctx.dll().device(api, this)?.creation;
    let (chain, shape) = build(ctx, api, this, focus, frame)?;
    let depth = frame.depth.map(|format| build_depth(ctx, api, this, shape, format)).transpose()?;
    let target = *chain.backs.first().ok_or(state("裏の面の無い装置"))?;
    for surface in std::iter::once(target).chain(depth) {
        pin(ctx.dll_mut(), api, surface)?;
    }
    let mut state = State { values: kept, recording: None };
    state.values.insert(Key::Viewport, vec![0, 0, shape.width, shape.height, 0, ONE]);
    if depth.is_some() {
        state.values.insert(Key::Render(ZENABLE), vec![1]);
    }
    if flags & SOFTWARE != 0 {
        state.values.insert(Key::Render(SOFTWARE_VERTICES), vec![1]);
    }
    let device = ctx.dll_mut().device_mut(api, this)?;
    (device.chain, device.auto_depth, device.target, device.depth) = (chain, depth, target, depth);
    (device.state, device.clip_status, device.drawing, device.lost) = (state, CLIP_STATUS, false, false);
    Ok(())
}

/// IDirect3D8::CreateDevice。
///
/// # 契約
/// - 拒む: IDirect3D8 でない、測っていない頼みか振る舞いの旗、窓が無い、尽きた資源、読めない引数、書けない出力先なら `End`
/// - 後: 裏の面の数を書き戻し、参照 1 の装置を書いて D3D_OK。拒む頼みは NULL を書いて INVALIDCALL。最後のエラーは、頼みを見た後ならどちらも ERROR_ACCESS_DENIED @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域かオブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Index, ValueType, Hwnd, Flags, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, D3d8>, (this, adapter, kind, focus, flags, present, out): (ComObject, Index, ValueType, Hwnd, Flags, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3D8::CreateDevice";
    ctx.dll().factory(API, this.0)?;
    if adapter.0 != 0 || !matches!(kind.0, 1 | 2) {
        return refuse(ctx, API, None, present.get(), out.get());
    }
    match behavior(flags.0) {
        Behavior::Accepted => {}
        Behavior::Refused => return refuse(ctx, API, None, present.get(), out.get()),
        Behavior::Impure => {
            ctx.set_last_error(WinError::SUCCESS)?;
            return refuse(ctx, API, None, present.get(), out.get());
        }
    }
    if flags.0 & !BEHAVIORS != 0 {
        return Err(unsupported(API, D3d8Case::DeviceBehavior));
    }
    let words: [u32; PRESENT] = get_words(ctx, API, present.get())?;
    let verdict = settle(words, Purpose::Device).map_err(|case| unsupported(API, case))?;
    put_format(ctx, API, present.get(), words, verdict)?;
    let frame = match verdict {
        Verdict::Accepted(frame) => frame,
        Verdict::Refused => return refuse(ctx, API, None, present.get(), out.get()),
        Verdict::Unmoded => {
            let finish = Finish::Refused { out: Some(out.get()) };
            return screen::run(ctx, Change::new(None, Some(screen::screen_size(ctx)), None, finish));
        }
        Verdict::Corrected(count) => {
            ctx.set_last_error(WinError::ACCESS_DENIED)?;
            return refuse(ctx, API, Some(count), present.get(), out.get());
        }
    };
    if frame.full {
        let window = if frame.window == 0 { focus.0 } else { frame.window };
        let cover = screen::covering(ctx, API, window, None)?;
        let finish = Finish::Create { factory: this.0, creation: [adapter.0, kind.0, focus.0, flags.0], frame, present: present.get(), out: out.get() };
        return screen::run(ctx, Change::new(None, Some([frame.width, frame.height]), Some(cover), finish));
    }
    let device = Device::of(this.0, [adapter.0, kind.0, focus.0, flags.0]);
    let made = new_object(ctx, 1, Some(this.0), Kind::Device(Box::new(device)))?;
    equip(ctx, API, made, frame, Values::new())?;
    if flags.0 & FPU_PRESERVE == 0 {
        super::needs::use_single_precision(ctx)?;
    }
    ctx.set_last_error(WinError::ACCESS_DENIED)?;
    put_count(ctx, API, present.get(), frame.count)?;
    put_words(ctx, API, out.get(), &[made])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetDirect3D。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 参照を増やした IDirect3D8 を書いて D3D_OK。NULL の出力先は INVALIDCALL @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_direct3d(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetDirect3D";
    let factory = ctx.dll().device(API, this.0)?.factory;
    if out.get() == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    give(ctx, API, factory, out.get())
}

/// IDirect3DDevice8::GetDeviceCaps。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でない、測っていない振る舞いの旗、書けない出力先なら `End`
/// - 後: 振る舞いの旗で変わる D3DCAPS8 を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_device_caps(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetDeviceCaps";
    let [_, kind, _, flags] = ctx.dll().device(API, this.0)?.creation;
    let caps = device_caps(kind, flags).ok_or(unsupported(API, D3d8Case::DeviceBehavior))?;
    put_words(ctx, API, out.get(), &caps)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetDisplayMode。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: 今の表示モードを書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_display_mode(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetDisplayMode";
    ctx.dll().device(API, this.0)?;
    let shown = display_mode(ctx);
    put_words(ctx, API, out.get(), &shown)?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice8::GetCreationParameters。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら `End`
/// - 後: アダプター・種類・窓・振る舞いを書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d8>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_creation_parameters(ctx: &mut Ctx<'_, '_, D3d8>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice8::GetCreationParameters";
    let creation = ctx.dll().device(API, this.0)?.creation;
    put_words(ctx, API, out.get(), &creation)?;
    Ok(Reply::Return(D3D_OK))
}
