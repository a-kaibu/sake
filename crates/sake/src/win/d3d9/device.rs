//! IDirect3DDevice9: 作ること、作ったときの値を返す方法、裏の面・深度の面、変換の行列。
//!
//! 実機 (guest/d3d9init.golden): 窓の装置は裏の面の大きさ 0 を描く窓のクライアント領域、形式 0 を今の表示の形式、数 0 を 1 とし、
//! 決めた値を D3DPRESENT_PARAMETERS に書き戻す。D3DCAPS9 は振る舞いの旗で変わる ([`super::adapter::device_caps`])。

use std::collections::BTreeMap;

use super::adapter::{DISPLAY_MODE, device_caps};
use super::bits::{A8R8G8B8, DepthFormat, X8R8G8B8};
use super::image::{Image, POOL_DEFAULT, Pixels, Shape, get_words, put_words};
use super::object::{Kind, Surface, new_object, retain};
use super::state::State;
use super::rendertarget::Viewport;
use super::{D3D_OK, D3d9, NOTFOUND, INVALIDCALL};
use crate::end::End;
use crate::guest::host_len;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use crate::win::d3d::IDENTITY;
use crate::win::error::WinError;

/// D3DUSAGE_RENDERTARGET。
pub(super) const USAGE_RENDERTARGET: u32 = 1;
/// D3DUSAGE_DEPTHSTENCIL。
const USAGE_DEPTHSTENCIL: u32 = 2;
/// D3DCREATE_FPU_PRESERVE。
const FPU_PRESERVE: u32 = 2;
/// 一度に描ける先の数 (D3DCAPS9 の NumSimultaneousRTs)。
pub(super) const TARGETS: u32 = 4;
/// 1.0 のビット。
pub(super) const ONE: u32 = 0x3F80_0000;

/// 装置の裏の面の連なり。
#[derive(Debug)]
pub(super) struct Backs {
    /// 0 番の裏の面。Present が表へ出す。
    pub(super) first: u32,
    /// Present で画素を回す連なり。裏の面が一つなら無い。
    pub(super) flip: Option<Flip>,
}

/// 裏の面が二つ以上の連なりの、0 番の後。
#[derive(Debug)]
pub(super) struct Flip {
    /// 1 番からの裏の面。
    pub(super) later: Vec<u32>,
    /// 表に出ている面の画素。
    pub(super) front: Pixels,
}

impl Backs {
    /// 1 番からの裏の面。
    ///
    /// # 契約
    /// - 後: 番号の順の番地。裏の面が一つなら空 @test(sake::guests d3d9flip::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> &[u32])]
    pub(super) const fn later(&self) -> &[u32] {
        match &self.flip {
            Some(flip) => flip.later.as_slice(),
            None => &[],
        }
    }
}

/// IDirect3DDevice9 の状態。
#[derive(Debug)]
pub(super) struct Device {
    /// 作った IDirect3D9 のオブジェクト。
    pub(super) factory: u32,
    /// D3DDEVICE_CREATION_PARAMETERS (アダプター、装置の種類、窓、振る舞いの旗)。
    creation: [u32; 4],
    /// 表へ出す先の窓。
    pub(super) window: u32,
    /// 裏の面のオブジェクト。
    pub(super) backs: Backs,
    /// 自動の深度の面のオブジェクト。
    pub(super) depth: Option<u32>,
    /// 描く先の面のオブジェクト。
    pub(super) target: u32,
    /// 描く先の中の、描くことと塗ることを収める範囲。
    pub(super) viewport: Viewport,
    /// 据えた変換の行列 (番号から)。
    transforms: BTreeMap<u32, [u32; 16]>,
    /// 描画の状態と据えた資源と場面。
    pub(super) state: State,
}

impl Device {
    /// 装置と共に消える面のオブジェクト。
    ///
    /// # 契約
    /// - 後: 裏の面と自動の深度の面の番地
    ///
    /// 篩型で絞らない: 番地はどの値でも (写すだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u32>)]
    pub(super) fn surfaces(&self) -> Vec<u32> {
        std::iter::once(self.backs.first).chain(self.backs.later().iter().copied()).chain(self.depth).collect()
    }
}

/// D3DPRESENT_PARAMETERS の自動の深度の面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AutoDepth {
    /// 作らない。形式の語は使われず、そのまま書き戻す。
    Absent {
        /// 形式の語。
        word: u32,
    },
    /// 作る。
    Made(DepthFormat),
}

impl AutoDepth {
    /// 自動の深度の面を作るかの語と形式の語から。
    ///
    /// # 契約
    /// - 拒む: 作るかの語が 0 か 1 でないか、作る形式を測っていなければ `None`
    /// - 後: [`AutoDepth::words`] の逆 @kani(d3d9_present_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (分けるだけ)
    #[flux_rs::spec(fn(u32, u32) -> Option<Self>)]
    const fn from_words(enabled: u32, word: u32) -> Option<AutoDepth> {
        match (enabled, DepthFormat::from_word(word)) {
            (0, _) => Some(AutoDepth::Absent { word }),
            (1, Some(format)) => Some(AutoDepth::Made(format)),
            _ => None,
        }
    }

    /// 自動の深度の面を作るかの語と形式の語。
    ///
    /// # 契約
    /// - 後: [`AutoDepth::from_words`] の逆 @kani(d3d9_present_round_trip)
    #[flux_rs::spec(fn(Self) -> [u32; 2])]
    const fn words(self) -> [u32; 2] {
        match self {
            AutoDepth::Absent { word } => [0, word],
            AutoDepth::Made(format) => [1, format.word()],
        }
    }
}

/// 窓に描く装置の、測った組の D3DPRESENT_PARAMETERS。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Present {
    /// 裏の面の幅 (0 は窓に合わせる)。
    width: u32,
    /// 裏の面の高さ (0 は窓に合わせる)。
    height: u32,
    /// 裏の面の形式 (0 は表示の形式)。
    format: u32,
    /// 裏の面の数 (0 は 1)。
    count: u32,
    /// 表への出し方 (D3DSWAPEFFECT)。
    swap: u32,
    /// 描く窓。
    window: u32,
    /// 自動の深度の面の形式。作らないときは語をそのまま覚える。
    depth: AutoDepth,
    /// 旗 (D3DPRESENTFLAG_*)。
    flags: u32,
    /// 表への出しの間隔。
    interval: u32,
}

impl Present {
    /// 十四語から。窓でない装置、標本を重ねる面、測っていない値なら `None`。
    ///
    /// # 契約
    /// - 拒む: 窓に描かない、標本の数か質が 0 でない、形式が 0・X8R8G8B8・A8R8G8B8 でない、表への出し方が、裏の面が三つまでの DISCARD か一つの COPY でない、深度の形式が D16・D24X8・D24S8 でない、更新の速さが 0 でなければ `None`
    /// - 後: 語の並びの順の欄 @test(sake::guests d3d9init::the_default_host_matches_windows) @kani(d3d9_present_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (測っていない値は拒む)
    #[flux_rs::spec(fn([u32; 14]) -> Option<Self>)]
    pub(super) fn from_words(words: [u32; 14]) -> Option<Self> {
        let [width, height, format, count, samples, quality, swap, window, windowed, depth, depth_format, flags, refresh, interval] = words;
        let known = matches!(format, 0 | X8R8G8B8 | A8R8G8B8) && matches!((swap, count), (1, 0..=3) | (3, 0 | 1)) && windowed == 1;
        let plain = (samples, quality, refresh) == (0, 0, 0);
        let depth = AutoDepth::from_words(depth, depth_format)?;
        (known && plain).then_some(Present { width, height, format, count, swap, window, depth, flags, interval })
    }

    /// D3DPRESENT_PARAMETERS の十四語。
    ///
    /// # 契約
    /// - 後: [`Present::from_words`] の逆 @kani(d3d9_present_round_trip)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    #[flux_rs::spec(fn(Self) -> [u32; 14])]
    pub(super) const fn words(self) -> [u32; 14] {
        let [depth, depth_format] = self.depth.words();
        [self.width, self.height, self.format, self.count, 0, 0, self.swap, self.window, 1, depth, depth_format, self.flags, 0, self.interval]
    }

    /// 0 の欄を決める。
    ///
    /// # 契約
    /// - 後: 幅と高さが 0 なら `client` の、形式が 0 なら `display`、数が 0 なら 1。他の欄は変わらない @test(sake::guests d3d9init::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self, (u32, u32), u32) -> Self)]
    pub(super) fn settled(self, client: (u32, u32), display: u32) -> Self {
        let or = |given: u32, else_: u32| if given == 0 { else_ } else { given };
        Present { width: or(self.width, client.0), height: or(self.height, client.1), format: or(self.format, display), count: self.count.max(1), ..self }
    }
}

/// D3DPRESENT_INTERVAL_ONE。
const INTERVAL_ONE: u32 = 1;

/// 装置と共に作る面を、見せる参照 0 で作る。
///
/// # 契約
/// - 拒む: 尽きた資源なら `End`
/// - 後: 装置 `device` の持つ新しい面の番地
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, u32, Image) -> Result<u32, End>)]
fn implicit(ctx: &mut Ctx<'_, '_, D3d9>, device: u32, image: Image) -> Result<u32, End> {
    new_object(ctx, 0, Kind::Surface(Surface::Implicit { device, image }))
}

/// IDirect3D9::CreateDevice。
///
/// # 契約
/// - 拒む: IDirect3D9 でない、既定のアダプターの HAL でない装置、測っていない振る舞いの旗か D3DPRESENT_PARAMETERS、無い窓、書けない出力先、尽きた資源なら `End`
/// - 後: 決めた D3DPRESENT_PARAMETERS を書き戻し、参照 1 の新しい装置。IDirect3D9 の参照は一つ増え、最後のエラーはプロセスで最初の装置か、間隔が D3DPRESENT_INTERVAL_ONE の装置なら 0、他は ERROR_ACCESS_DENIED、D3DCREATE_FPU_PRESERVE が無ければ x87 の計算は単精度 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, D3d9>, (this, adapter, kind, focus, behavior, present, out): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3D9::CreateDevice";
    ctx.dll().factory(API, this)?;
    if (adapter, kind) != (0, 1) {
        return Err(unsupported(API, D3d9Case::DeviceType));
    }
    device_caps(behavior).ok_or(unsupported(API, D3d9Case::DeviceBehavior))?;
    let asked = Present::from_words(get_words(ctx, API, present)?).ok_or(unsupported(API, D3d9Case::PresentParameters))?;
    // 描く窓を渡さなければ、焦点の窓に描く。
    let window = if asked.window == 0 { focus } else { asked.window };
    let client = super::needs::client_size(ctx, window).ok_or(unsupported(API, D3d9Case::WindowMissing))?;
    let [_, _, _, display] = DISPLAY_MODE;
    let settled = asked.settled(client, display);
    let made = ctx.com_object(&super::vtables::IDIRECT3DDEVICE9)?;
    let shape = Shape { format: settled.format, usage: USAGE_RENDERTARGET, pool: POOL_DEFAULT, width: settled.width, height: settled.height };
    let first = implicit(ctx, made, Image::hosted(shape)?)?;
    let mut later = Vec::new();
    for _ in 1..settled.count {
        later.push(implicit(ctx, made, Image::hosted(shape)?)?);
    }
    let flip = if later.is_empty() { None } else { Some(Flip { later, front: Image::hosted(shape)?.pixels }) };
    let depth = match settled.depth {
        AutoDepth::Made(format) => Some(implicit(ctx, made, Image::new(Shape { format: format.word(), usage: USAGE_DEPTHSTENCIL, ..shape }, Pixels::Depth))?),
        AutoDepth::Absent { .. } => None,
    };
    let device = Device { factory: this, creation: [adapter, kind, focus, behavior], window, backs: Backs { first, flip }, depth, target: first, viewport: Viewport::whole(shape), transforms: BTreeMap::new(), state: State::new(depth.is_some()) };
    ctx.dll_mut().adopt(made, 1, Kind::Device(Box::new(device)));
    retain(ctx.dll_mut(), API, this)?;
    if behavior & FPU_PRESERVE == 0 {
        super::needs::single_precision(ctx)?;
    }
    let again = std::mem::replace(&mut ctx.dll_mut().device_made, true);
    ctx.set_last_error(if again && settled.interval != INTERVAL_ONE { WinError::ACCESS_DENIED } else { WinError::SUCCESS })?;
    put_words(ctx, API, present, &settled.words())?;
    put_words(ctx, API, out, &[made])?;
    Ok(Reply::Return(D3D_OK))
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn test_cooperative_level(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice9::TestCooperativeLevel", this)?;
    Ok(Reply::Return(D3D_OK))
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_dialog_box_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this, _): (u32, u32)) -> Result<Reply, End> {
    Ok(Reply::Return(dialog_answer(ctx.dll().device("IDirect3DDevice9::SetDialogBoxMode", this)?.state.scene)))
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_direct3d(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetDirect3D";
    let factory = ctx.dll().device(API, this)?.factory;
    give(ctx, API, factory, out)
}

/// 在るオブジェクト `object` の参照を増やして `out` に書く。
///
/// # 契約
/// - 拒む: オブジェクトでないか、書けない出力先なら `End`
/// - 後: `out` は `object` で、参照が一つ増えて D3D_OK
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, u32) -> Result<Reply, End>)]
pub(super) fn give(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, object: u32, out: u32) -> Result<Reply, End> {
    retain(ctx.dll_mut(), api, object)?;
    put_words(ctx, api, out, &[object])?;
    Ok(Reply::Return(D3D_OK))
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_device_caps(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetDeviceCaps";
    let [_, _, _, behavior] = ctx.dll().device(API, this)?.creation;
    let caps = device_caps(behavior).ok_or(unsupported(API, D3d9Case::DeviceBehavior))?;
    put_words(ctx, API, out, &caps)?;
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_display_mode(ctx: &mut Ctx<'_, '_, D3d9>, (this, chain, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetDisplayMode";
    ctx.dll().device(API, this)?;
    if chain != 0 {
        return Err(unsupported(API, D3d9Case::BackBufferIndex));
    }
    put_words(ctx, API, out, &DISPLAY_MODE)?;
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_creation_parameters(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetCreationParameters";
    let creation = ctx.dll().device(API, this)?.creation;
    put_words(ctx, API, out, &creation)?;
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn get_number_of_swap_chains(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    ctx.dll().device("IDirect3DDevice9::GetNumberOfSwapChains", this)?;
    Ok(Reply::Return(1))
}

/// IDirect3DDevice9::GetBackBuffer。
///
/// # 契約
/// - 拒む: 装置でない、0 番でないスワップチェーン、裏の面の数を超える番号、D3DBACKBUFFER_TYPE_MONO でない種類、書けない出力先なら `End`
/// - 後: `out` に裏の面を書き、その参照が一つ増える @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_back_buffer(ctx: &mut Ctx<'_, '_, D3d9>, (this, chain, index, kind, out): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetBackBuffer";
    let backs = &ctx.dll().device(API, this)?.backs;
    let (0, 0, Some(back)) = (chain, kind, std::iter::once(backs.first).chain(backs.later().iter().copied()).nth(host_len(index))) else {
        return Err(unsupported(API, D3d9Case::BackBufferIndex));
    };
    give(ctx, API, back, out)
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
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_render_target(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetRenderTarget";
    let device = ctx.dll().device(API, this)?;
    match (index, device.depth) {
        (0, _) => {
            let target = device.target;
            give(ctx, API, target, out)
        }
        (TARGETS, Some(depth)) => give(ctx, API, depth, out),
        (1..TARGETS, _) => {
            put_words(ctx, API, out, &[0])?;
            Ok(Reply::Return(NOTFOUND))
        }
        (TARGETS.., _) => Err(unsupported(API, D3d9Case::TargetIndex)),
    }
}

/// IDirect3DDevice9::GetDepthStencilSurface。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 深度の面が在れば書いてその参照が一つ増え、無ければ NULL を書いて NOTFOUND @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_depth_stencil_surface(ctx: &mut Ctx<'_, '_, D3d9>, (this, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetDepthStencilSurface";
    if let Some(depth) = ctx.dll().device(API, this)?.depth {
        return give(ctx, API, depth, out);
    }
    put_words(ctx, API, out, &[0])?;
    Ok(Reply::Return(NOTFOUND))
}

/// Direct3D 9 に在る変換の番号 (D3DTS_VIEW・PROJECTION・TEXTURE0 から 7・WORLDMATRIX の 0 から 255) か。
///
/// # 契約
/// - 後: 2、3、16 から 23、256 から 511 なら真 @kani(d3d9_transform_states)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn is_transform(state: u32) -> bool {
    matches!(state, 2 | 3 | 16..=23 | 256..=511)
}

/// IDirect3DDevice9::SetTransform。
///
/// # 契約
/// - 拒む: 装置でない、無い番号、読めない行列なら `End`
/// - 後: 番号の行列はその十六語 @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために `Env::mem` で書き換えられる形で借りる。装置は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_transform(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, matrix): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::SetTransform";
    ctx.dll().device(API, this)?;
    if !is_transform(index) {
        return Err(unsupported(API, D3d9Case::TransformState));
    }
    let words = get_words(ctx, API, matrix)?;
    ctx.dll_mut().device_mut(API, this)?.transforms.insert(index, words);
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::GetTransform。
///
/// # 契約
/// - 拒む: 装置でない、無い番号、書けない出力先なら `End`
/// - 後: `out` に据えた行列 (据えていなければ単位行列) @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_transform(ctx: &mut Ctx<'_, '_, D3d9>, (this, index, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::GetTransform";
    let device = ctx.dll().device(API, this)?;
    if !is_transform(index) {
        return Err(unsupported(API, D3d9Case::TransformState));
    }
    let matrix = device.transforms.get(&index).copied().unwrap_or(IDENTITY);
    put_words(ctx, API, out, &matrix)?;
    Ok(Reply::Return(D3D_OK))
}
