//! 装置: D3D11CreateDevice と、装置そのものを尋ねる ID3D11Device の方法。

use sake_d3d11_core::ten::Support;
use sake_d3d11_core::address::Table;
use kome::ThreadId;
use sake_d3d11_core::gate::Gate;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::win::args::{ComObject, DataLength, Flags, Hinstance, Number, Revision, ValueType, WorkOrder};
use super::Kind as Child;
use sake_d3d11_core::device::{Accepted, accepted, known_level};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::watches::Watches;
use crate::dxgi::object::{Kind, face, place, put};
use sake_d3d11_core::faces::{Face, Shape};
use crate::dxgi::{Dxgi, E_INVALIDARG, INVALID_CALL, SDK_COMPONENT_MISSING, SOFTWARE_ADAPTER, S_FALSE, UNSUPPORTED};
use crate::dxgi::swap::spec::{ALPHA_IGNORE, Legacy, legacy};
use crate::dxgi::swap::{Flaw, Plan, chain_on, plan};
use sake::win::args::Hwnd;
use sake::win::ole32::com::S_OK;

/// 実装している d3d11 の関数。
pub static APIS: [Api; 2] = [
    api!(D3d11, "D3D11CreateDevice", create_device),
    api!(D3d11, "D3D11CreateDeviceAndSwapChain", create_device_and_swap_chain),
];

/// D3D11_SDK_VERSION。
const SDK_VERSION: u32 = 7;

/// D3D_DRIVER_TYPE_UNKNOWN。
const UNKNOWN: u32 = 0;
/// D3D_DRIVER_TYPE_HARDWARE。
const HARDWARE: u32 = 1;
/// D3D_DRIVER_TYPE_WARP。
const WARP: u32 = 5;

/// 段の並びを渡さないときの能力の段。
const DEFAULT_LEVEL: u32 = 0xB000;

/// D3D11_CREATE_DEVICE_SINGLETHREADED と D3D10_CREATE_DEVICE_SINGLETHREADED。
const SINGLE_THREADED: u32 = 1;
/// D3D10_DRIVER_TYPE_NULL。
const NULL_TEN: u32 = 2;
/// D3D11_CREATE_DEVICE_BGRA_SUPPORT。
const BGRA_SUPPORT: u32 = 0x20;
/// 装置の状態。
#[derive(Debug, Save)]
pub(crate) struct Device {
    /// 能力の段 (D3D_FEATURE_LEVEL)。
    #[save(1)]
    level: u32,
    /// 作った旗 (D3D11_CREATE_DEVICE_FLAG)。
    #[save(2)]
    flags: u32,
    /// 描画器の中の誤りを例外にする旗 (D3D11_RAISE_FLAG)。
    #[save(3)]
    raise: u32,
    /// 描画器の仕事の順 (IDXGIDevice の GPUThreadPriority)。
    #[save(4, absent = 0)]
    urgency: i32,
    /// 出すのを待つ画面の数の上限 (IDXGIDevice1 の MaximumFrameLatency)。
    #[save(5, absent = LATENCY)]
    latency: u32,
    /// D3D10CreateDevice で作った装置の、ドライバの種類 (D3D10_DRIVER_TYPE)。D3D11 の装置は `None`。
    #[save(6, absent = None)]
    ten: Option<u32>,
    /// ID3D10Multithread::SetMultithreadProtected で決めた守りの旗。決めていなければ `None`。
    #[save(7, absent = None)]
    protected: Option<bool>,
    /// ID3D10Multithread::Enter の錠。
    #[save(8, absent = Gate::default())]
    pub(crate) gate: Gate<ThreadId>,
}

/// 作った装置の、出すのを待つ画面の数の上限。
const LATENCY: u32 = 3;

impl Device {
    /// D3D10 の装置としての、D3D11 の旗が `support` の形 `format` の旗。
    pub(crate) const fn ten_support(&self, format: u32, support: u32) -> u32 {
        sake_d3d11_core::ten::format_support(Support { format, level: self.level, uses: support })
    }

    /// D3D10 の装置としての頂点のバッファの口の数。
    pub(crate) const fn vertex_slots(&self) -> u32 {
        sake_d3d11_core::ten::vertex_slots(self.level)
    }

    /// 青が先の形式で描けるか (D3D11_CREATE_DEVICE_BGRA_SUPPORT)。
    pub(crate) const fn draws_bgra(&self) -> bool {
        self.flags & BGRA_SUPPORT != 0
    }

    /// 何も描かないドライバ (D3D10_DRIVER_TYPE_NULL) の装置か。
    pub(crate) const fn draws_nothing(&self) -> bool {
        matches!(self.ten, Some(NULL_TEN))
    }

    /// 能力の段 (D3D_FEATURE_LEVEL)。
    pub(crate) const fn level(&self) -> u32 {
        self.level
    }

    /// D3D10 の装置か。
    pub(crate) const fn is_ten(&self) -> bool {
        self.ten.is_some()
    }

    /// 守りの旗。初めは D3D10 の装置だけが立っている (guest/d3d10mt.golden)。
    ///
    /// # 契約
    /// - 後: 決めていなければ装置が D3D10 のものか @test(sake::guests d3d10mt::the_default_host_matches_windows)
    pub(crate) fn protected(&self) -> bool {
        self.protected.absent_with(Absent::Unset, || self.ten.is_some())
    }

    /// 守りの旗を決めて、前の旗を返す。
    ///
    /// # 契約
    /// - 後: 旗は `on` で、返すのは前の旗 @test(sake::guests d3d10mt::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(crate) fn protect(&mut self, on: bool) -> bool {
        let before = self.protected();
        self.protected = Some(on);
        before
    }

    /// QueryInterface の形。
    ///
    /// # 契約
    /// - 後: D3D10 の装置は ten、SINGLETHREADED の旗が無ければ multithread @test(sake::guests d3d10make::the_default_host_matches_windows)
    pub(crate) const fn shape(&self) -> Shape {
        Shape::Device { ten: self.ten.is_some(), multithread: self.multithread() }
    }

    /// 直ちの文脈も含め、複数のスレッドの守りを持つか (SINGLETHREADED の旗が無い)。
    pub(crate) const fn multithread(&self) -> bool {
        self.flags & SINGLE_THREADED == 0
    }
}

/// ゲストの段の並び `levels` (`count` 個) の最初の段。
///
/// # 契約
/// - 拒む: 読めない番地か、知らない段があれば `End`
/// - 後: NULL なら 11_0、他は並びの先頭 (ソフトウェアの描画器はどの段も持つ) @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (Va, DataLength)) -> Result<u32, End>)]
fn requested_level(ctx: &mut Ctx<'_, '_, Dxgi>, (levels, count): (Va, DataLength)) -> Result<u32, End> {
    const API: &str = "D3D11CreateDevice";
    if levels.get() == 0 {
        return if count.0 == 0 { Ok(DEFAULT_LEVEL) } else { Err(unsupported(API, D3d11Case::FeatureLevel)) };
    }
    if count.0 == 0 {
        return Err(unsupported(API, D3d11Case::FeatureLevel));
    }
    let mut first = None;
    for at in 0..count.0 {
        let addr = Table { base: levels.get(), stride: 4 }.at(at).map(Va::new).ok_or(unsupported(API, D3d11Case::BadPointer))?;
        let level: u32 = abi::read_value(ctx.process(), ctx.env(), addr).or_unsupported(API, D3d11Case::BadPointer)?;
        if !known_level(level) {
            return Err(unsupported(API, D3d11Case::FeatureLevel));
        }
        first = first.or(Some(level));
    }
    first.ok_or(unsupported(API, D3d11Case::FeatureLevel))
}

/// 装置を作る関数の、鎖の無い引数。
#[derive(Clone, Copy)]
struct Asked {
    /// アダプタ。
    adapter: u32,
    /// 種類。
    kind: u32,
    /// ソフトウェアの描画器のモジュール。
    software: u32,
    /// 作る旗。
    flags: u32,
    /// 段の並びと数。
    levels: (Va, DataLength),
    /// SDK の版。
    sdk: u32,
}

/// 装置を作る関数の、出力先。0 は渡していない。
#[derive(Clone, Copy)]
struct Outs {
    /// 装置。
    device: u32,
    /// 段。
    level: u32,
    /// 直ちの文脈。
    context: u32,
    /// 鎖。
    chain: u32,
}

/// 渡した出力先の全てに 0 を書いて `code` を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 渡した出力先は 0 @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn refused_all(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, outs: Outs, code: u32) -> Result<Reply, End> {
    for out in [outs.device, outs.level, outs.context, outs.chain] {
        if out != 0 {
            put(ctx, api, out, &0u32.to_le_bytes())?;
        }
    }
    Ok(Reply::Return(code))
}

/// 古い形の鎖の説明 (`desc`) の鎖を作る段取りを立てる。拒む説明なら、装置を作らずに返す答えを最後のエラーと共に決める。
///
/// # 契約
/// - 拒む: 読めない番地か、測っていない説明なら `End`
/// - 後: 受ける説明は段取り、拒む説明は答え @test(sake::guests dxgilegacy::the_default_host_matches_windows) @test(sake::guests d3d10chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
fn legacy_plan(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, desc: u32) -> Result<Result<Plan, u32>, End> {
    let words: [u32; 15] = abi::read_value(ctx.process(), ctx.env(), Va::new(desc)).or_unsupported(api, D3d11Case::BadPointer)?;
    let Legacy { window, desc, full } = legacy(words);
    let planned = if window == 0 { Err(Flaw::Early(INVALID_CALL)) } else { plan(ctx, api, Hwnd(window), desc, full, ALPHA_IGNORE)? };
    Ok(match planned {
        Ok(plan) => Ok(plan),
        Err(flaw) => {
            ctx.set_last_error(WinError::SUCCESS)?;
            Err(match flaw {
                Flaw::Unmeasured(case) => return Err(unsupported(api, case)),
                Flaw::Early(code) => code,
                Flaw::Late(code) => {
                    ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
                    code
                }
            })
        }
    })
}

/// 段取りがあれば、装置 `made` に窓へ写す鎖を作る。
///
/// # 契約
/// - 拒む: 大きすぎる鎖なら `End`
/// - 後: 段取りがあれば鎖の番地、なければ `None` @test(sake::guests dxgilegacy::the_default_host_matches_windows) @test(sake::guests d3d10chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作る途中で止まる
///
/// 篩型で絞らない: 段取りはどれでも (受け取って作るだけ)
fn planned_chain(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, made: Id, planned: Option<Plan>) -> Result<Option<u32>, End> {
    let Some(plan) = planned else { return Ok(None) };
    match chain_on(ctx, api, made, plan)? {
        Ok(addr) => Ok(Some(addr)),
        Err(_) => Err(unsupported(api, D3d11Case::HugeChain)),
    }
}

/// 装置と直ちの文脈を作り、渡した出力先に書く。`chain` があれば窓へ写す鎖も作る。
///
/// 実機 (guest/d3d11device.golden・dxgilegacy.golden): アダプタを渡すなら種類は UNKNOWN、渡さないなら UNKNOWN の他。
/// 装置も文脈も鎖も頼まなければ S_FALSE で最後のエラーは ERROR_MOD_NOT_FOUND (段は書く)。鎖の説明が拒まれれば、装置を作らずに
/// 渡した出力先へ 0 を書き、最後のエラーは装置を作った後の 0 (作りかけの鎖は ERROR_FILE_NOT_FOUND)。
///
/// # 契約
/// - 拒む: 測っていない種類・旗・段・組、アダプタでないポインタ、書けない番地なら `End`
/// - 後: 受ければ、頼んだ装置 (文脈を頼めば参照が一つ多い)・文脈・段・鎖を書いて S_OK で、最後のエラーは 0 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
fn open(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, asked: Asked, outs: Outs, desc: u32) -> Result<Reply, End> {
    let fits = match (asked.adapter, asked.kind) {
        (0, WARP) => true,
        (0, UNKNOWN) | (1.., HARDWARE) => false,
        (1.., UNKNOWN) if asked.software == 0 => true,
        _ => return Err(unsupported(api, D3d11Case::DriverType)),
    };
    let answer = if fits && asked.sdk == SDK_VERSION { accepted(asked.flags).ok_or(unsupported(api, D3d11Case::CreationFlags))? } else { Accepted::Bad };
    let refused = match answer {
        Accepted::Made => None,
        Accepted::Missing => Some(SDK_COMPONENT_MISSING),
        Accepted::Unsupported => Some(UNSUPPORTED),
        Accepted::Bad => Some(E_INVALIDARG),
    };
    if let Some(code) = refused {
        return refused_all(ctx, api, outs, code);
    }
    let chosen = requested_level(ctx, asked.levels)?;
    let wants_chain = outs.chain != 0 && desc != 0;
    if outs.device == 0 && outs.context == 0 && !wants_chain {
        if outs.chain != 0 {
            return Err(unsupported(api, D3d11Case::NullOut));
        }
        if outs.level != 0 {
            put(ctx, api, outs.level, &chosen.to_le_bytes())?;
        }
        ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
        return Ok(Reply::Return(S_FALSE));
    }
    let planned = if wants_chain {
        match legacy_plan(ctx, api, desc)? {
            Ok(plan) => Some(plan),
            Err(code) => return refused_all(ctx, api, outs, code),
        }
    } else {
        None
    };
    let (made, child) = born(ctx, api, asked.adapter, Device { level: chosen, flags: asked.flags, raise: 0, urgency: 0, latency: LATENCY, ten: None, protected: None, gate: Gate::default() })?;
    if outs.context != 0 {
        ctx.dll_mut().retain(child)?;
    }
    if outs.device != 0 {
        ctx.dll_mut().retain(made)?;
    }
    ctx.mark(sake::win::companions::Deed::Device);
    ctx.set_last_error(WinError::SUCCESS)?;
    let chain = planned_chain(ctx, api, made, planned)?;
    if outs.device != 0 {
        let address = face(ctx, made, Face::Main)?;
        put(ctx, api, outs.device, &address.to_le_bytes())?;
    }
    if outs.context != 0 {
        let address = face(ctx, child, Face::Main)?;
        put(ctx, api, outs.context, &address.to_le_bytes())?;
    }
    if outs.level != 0 {
        put(ctx, api, outs.level, &chosen.to_le_bytes())?;
    }
    if outs.chain != 0 {
        put(ctx, api, outs.chain, &chain.absent(Absent::Omitted, 0).to_le_bytes())?;
    }
    Ok(Reply::Return(S_OK))
}

/// D3D11CreateDevice。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va)) -> Result<Reply, End>)]
fn create_device(ctx: &mut Ctx<'_, '_, Dxgi>, (adapter, kind, software, flags, levels, count, sdk, device, level, context): (ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va)) -> Result<Reply, End> {
    let asked = Asked { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, levels: (levels, count), sdk: sdk.0 };
    let outs = Outs { device: device.get(), level: level.get(), context: context.get(), chain: 0 };
    open(ctx, "D3D11CreateDevice", asked, outs, 0)
}

/// D3D11CreateDeviceAndSwapChain。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn create_device_and_swap_chain(ctx: &mut Ctx<'_, '_, Dxgi>, (adapter, kind, software, flags, levels, count, sdk, desc, chain, device, level, context): (ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    let asked = Asked { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, levels: (levels, count), sdk: sdk.0 };
    let outs = Outs { device: device.get(), level: level.get(), context: context.get(), chain: chain.get() };
    open(ctx, "D3D11CreateDeviceAndSwapChain", asked, outs, desc.get())
}

/// ID3D11Device::GetFeatureLevel。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 作ったときの段 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_feature_level(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().level_now("ID3D11Device::GetFeatureLevel", this.0)?))
}

/// ID3D11Device::GetCreationFlags。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 作った旗 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_creation_flags(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().device("ID3D11Device::GetCreationFlags", this.0)?.1.flags))
}

/// ID3D11Device::GetDeviceRemovedReason — ソフトウェアの描画器の装置は外れない。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: S_OK @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_device_removed_reason(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().device("ID3D11Device::GetDeviceRemovedReason", this.0)?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::GetExceptionMode。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 最後に受けた旗、初めは 0 @test(sake::guests d3d11device::the_default_host_matches_windows) @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_exception_mode(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().device("ID3D11Device::GetExceptionMode", this.0)?.1.raise))
}

/// ID3D11Device::SetExceptionMode。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 0 か D3D11_RAISE_FLAG_DRIVER_INTERNAL_ERROR (1) なら持って S_OK、他は何も変えず E_INVALIDARG @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn set_exception_mode(ctx: &mut Ctx<'_, '_, Dxgi>, (this, flags): (ComObject, Flags)) -> Result<Reply, End> {
    let device = ctx.dll_mut().device_mut("ID3D11Device::SetExceptionMode", this.0)?;
    if flags.0 > 1 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    device.raise = flags.0;
    Ok(Reply::Return(S_OK))
}

/// ID3D11Device::CheckCounterInfo — ソフトウェアの描画器は、装置ごとの数え上げを持たない。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 最後の番号 0、同時の数 0、見分けられる並びの単位 1 を書く @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn check_counter_info(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CheckCounterInfo";
    ctx.dll().device(API, this.0)?;
    put(ctx, API, out.get(), &[0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0])?;
    Ok(Reply::Return(0))
}

/// ID3D11Device::CheckCounter — ソフトウェアの描画器は、装置ごとの数え上げを持たない。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: どの種類でも出力先に触らず E_INVALIDARG @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va, Va, Va, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn check_counter(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _desc, _type, _active, _name, _names, _units, _unit, _text, _texts): (ComObject, Va, Va, Va, Va, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    ctx.dll().device("ID3D11Device::CheckCounter", this.0)?;
    Ok(Reply::Return(E_INVALIDARG))
}

/// ID3D11Device::CreateCounter — ソフトウェアの描画器は、装置ごとの数え上げを持たない。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: どの種類でも出力先に触らず E_INVALIDARG @test(sake::guests d3d11tags::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_counter(ctx: &mut Ctx<'_, '_, Dxgi>, (this, _desc, _out): (ComObject, Va, Va)) -> Result<Reply, End> {
    ctx.dll().device("ID3D11Device::CreateCounter", this.0)?;
    Ok(Reply::Return(E_INVALIDARG))
}

/// ID3D11Device::GetImmediateContext と、版 1・2 の装置の同じ方法 (文脈の面は一つ)。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 直ちの文脈の主な面を書き、参照を一つ増やす @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_immediate_context(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::GetImmediateContext";
    let (device, state) = ctx.dll().device(API, this.0)?;
    if state.draws_nothing() {
        // 何も描かないドライバの装置の文脈が描かないことは、まだ描く側に無い。文脈を渡さない。
        return Err(unsupported(API, D3d11Case::DriverType));
    }
    let context = ctx.dll().immediate(device)?;
    ctx.dll_mut().retain(context)?;
    let addr = face(ctx, context, Face::Main)?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(0))
}

/// IDXGIDevice::SetGPUThreadPriority。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: -7 から 7 なら持って S_OK、他は何も変えず E_INVALIDARG @test(sake::guests dxgiresource::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, WorkOrder)) -> Result<Reply, End>)]
pub(crate) fn set_thread_priority(ctx: &mut Ctx<'_, '_, Dxgi>, (this, value): (ComObject, WorkOrder)) -> Result<Reply, End> {
    let device = ctx.dll_mut().device_mut("IDXGIDevice::SetGPUThreadPriority", this.0)?;
    if !(-7..=7).contains(&value.0) {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    device.urgency = value.0;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice::GetGPUThreadPriority。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 最後に受けた順、初めは 0 を書いて S_OK。出力先が NULL なら E_INVALIDARG @test(sake::guests dxgiresource::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_thread_priority(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice::GetGPUThreadPriority";
    let value = ctx.dll().device(API, this.0)?.1.urgency;
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    put(ctx, API, out.get(), &value.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice::SetMaximumFrameLatency。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 0 から 16 なら持って S_OK、他は何も変えず DXGI_ERROR_INVALID_CALL @test(sake::guests dxgiresource::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Number)) -> Result<Reply, End>)]
pub(crate) fn set_frame_latency(ctx: &mut Ctx<'_, '_, Dxgi>, (this, value): (ComObject, Number)) -> Result<Reply, End> {
    /// 受ける最も大きい数。
    const DEEPEST: u32 = 16;
    let device = ctx.dll_mut().device_mut("IDXGIDevice::SetMaximumFrameLatency", this.0)?;
    if value.0 > DEEPEST {
        return Ok(Reply::Return(INVALID_CALL));
    }
    device.latency = value.0;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice::GetMaximumFrameLatency。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 最後に受けた数、初めは 3 を書いて S_OK。出力先が NULL なら DXGI_ERROR_INVALID_CALL @test(sake::guests dxgiresource::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(crate) fn get_frame_latency(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIDevice::GetMaximumFrameLatency";
    let value = ctx.dll().device(API, this.0)?.1.latency;
    if out.get() == 0 {
        return Ok(Reply::Return(INVALID_CALL));
    }
    put(ctx, API, out.get(), &value.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// IDXGIDevice3::Trim — 描画器の中の控えを手放す。sake の装置は控えを持たない。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: ゲストに見える状態は変わらない @test(sake::guests dxgiresource::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(crate) fn trim(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    ctx.dll().device("IDXGIDevice3::Trim", this.0)?;
    Ok(Reply::Return(0))
}

/// Direct3D 10 の装置を作る引数。
#[derive(Clone, Copy)]
pub(crate) struct Ten {
    /// アダプタ。
    pub adapter: u32,
    /// ドライバの種類 (D3D10_DRIVER_TYPE)。
    pub kind: u32,
    /// ソフトウェアの描画器のモジュール。
    pub software: u32,
    /// 作る旗。
    pub flags: u32,
    /// 能力の段 (D3D10_FEATURE_LEVEL1)。版が合わないなら `None`。
    pub level: Option<u32>,
    /// 装置の出力先。
    pub device: u32,
    /// 鎖の説明。装置だけを作る関数は 0。
    pub desc: u32,
    /// 鎖の出力先。装置だけを作る関数は 0。
    pub chain: u32,
}

/// D3D10CreateDevice・D3D10CreateDevice1 の装置と、D3D10CreateDeviceAndSwapChain(1) の装置と鎖を作る。
///
/// # 契約
/// - 拒む: 測っていないドライバの種類の組、書けない出力先なら `End`
/// - 後: ハードウェア・参照・何も描かない・WARP の種類 (アダプタを渡すならハードウェアだけ) の段の分かる装置は参照 1 (鎖があれば 2) で S_OK、最後のエラーは 0。
///   鎖の出力先は、説明があれば鎖、なければ NULL。装置の出力先が無いか段が分からなければ E_INVALIDARG で、渡した出力先に NULL を書き、
///   最後のエラーは ERROR_FILE_NOT_FOUND。鎖の説明が拒まれれば [`legacy_plan`] の答えで、渡した出力先に NULL を書く @test(sake::guests d3d10make::the_default_host_matches_windows) @test(sake::guests d3d10chain::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Ten) -> Result<Reply, End>)]
pub(crate) fn open_ten(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, asked: Ten) -> Result<Reply, End> {
    let fits = match (asked.adapter, asked.kind) {
        (0, 0..=2 | 5) | (1.., 0) if asked.software == 0 => true,
        (0, 3) if asked.software == 0 => false,
        (0, 4 | 6..) | (1.., 5) => false,
        _ => return Err(unsupported(api, D3d11Case::DriverType)),
    };
    let outs = Outs { device: asked.device, level: 0, context: 0, chain: asked.chain };
    let level = asked.level.filter(|_| fits && asked.device != 0);
    let Some(level) = level else {
        ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
        return refused_all(ctx, api, outs, E_INVALIDARG);
    };
    let planned = if asked.chain != 0 && asked.desc != 0 {
        match legacy_plan(ctx, api, asked.desc)? {
            Ok(plan) => Some(plan),
            Err(code) => return refused_all(ctx, api, outs, code),
        }
    } else {
        None
    };
    let (made, _) = born(ctx, api, asked.adapter, Device { level, flags: asked.flags, raise: 0, urgency: 0, latency: LATENCY, ten: Some(asked.kind), protected: None, gate: Gate::default() })?;
    ctx.dll_mut().retain(made)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    let chain = planned_chain(ctx, api, made, planned)?;
    let addr = face(ctx, made, Face::Device10)?;
    put(ctx, api, asked.device, &addr.to_le_bytes())?;
    if asked.chain != 0 {
        put(ctx, api, asked.chain, &chain.absent(Absent::Omitted, 0).to_le_bytes())?;
    }
    Ok(Reply::Return(S_OK))
}

/// 装置と直ちの文脈を置く (参照はまだ持たせない)。アダプタを渡さなければソフトウェアの描画器を新しい工場の下に置く。
///
/// # 契約
/// - 拒む: アダプタでない番地なら `End`
/// - 後: 装置の番号と、装置が内に持つ直ちの文脈の番号 @test(sake::guests d3d10make::the_default_host_matches_windows) @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, Device) -> Result<(Id, Id), End>)]
fn born(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, adapter: u32, device: Device) -> Result<(Id, Id), End> {
    let owner = match adapter {
        0 => {
            let factory = place(ctx.dll_mut(), Kind::Factory { first: true, watches: Watches::default() }, Vec::new(), Vec::new())?;
            place(ctx.dll_mut(), Kind::Adapter { index: SOFTWARE_ADAPTER }, vec![factory], Vec::new())?
        }
        adapter => ctx.dll().adapter(api, adapter)?.0,
    };
    let ten = device.is_ten();
    let made = place(ctx.dll_mut(), Kind::Device(Box::new(device)), vec![owner], Vec::new())?;
    let child = place(ctx.dll_mut(), Kind::Child(Child::Context(Box::default())), vec![made], Vec::new())?;
    ctx.dll_mut().keep(made, child)?;
    if ten {
        // ID3D11DeviceContext として渡す方は、D3D10 の方法の使う文脈と別。
        let detached = place(ctx.dll_mut(), Kind::Child(Child::Context(Box::default())), vec![made], Vec::new())?;
        ctx.dll_mut().keep(made, detached)?;
    }
    Ok((made, child))
}
/// ID3D10Device1::GetFeatureLevel。
///
/// # 契約
/// - 拒む: 装置でなければ `End`
/// - 後: 作ったときの段 @test(sake::guests d3d10make::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_feature_level_ten(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().device("ID3D10Device1::GetFeatureLevel", this.0)?.1.level))
}
