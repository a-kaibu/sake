//! D3D11CreateDevice と D3D11CreateDeviceAndSwapChain。
use super::*;

/// ゲストの段の並び `levels` (`count` 個) の最初の段。
///
/// # 契約
/// - 拒む: 読めない番地か、知らない段があれば `End`
/// - 後: NULL なら 11_0、他は並びの先頭 (ソフトウェアの描画器はどの段も持つ) @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (Va, DataLength)) -> Result<u32, End>)]
pub(super) fn requested_level(ctx: &mut Ctx<'_, '_, Dxgi>, (levels, count): (Va, DataLength)) -> Result<u32, End> {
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
pub(super) struct Asked {
    /// アダプタ。
    pub(super) adapter: u32,
    /// 種類。
    pub(super) kind: u32,
    /// ソフトウェアの描画器のモジュール。
    pub(super) software: u32,
    /// 作る旗。
    pub(super) flags: u32,
    /// 段の並びと数。
    pub(super) levels: (Va, DataLength),
    /// SDK の版。
    pub(super) sdk: u32,
}

/// 装置を作る関数の、出力先。0 は渡していない。
#[derive(Clone, Copy)]
pub(super) struct Outs {
    /// 装置。
    pub(super) device: u32,
    /// 段。
    pub(super) level: u32,
    /// 直ちの文脈。
    pub(super) context: u32,
    /// 鎖。
    pub(super) chain: u32,
}

/// 渡した出力先の全てに 0 を書いて `code` を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 渡した出力先は 0 @test(sake::guests dxgilegacy::the_default_host_matches_windows)
pub(super) fn refused_all(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, outs: Outs, code: u32) -> Result<Reply, End> {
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
/// - 拒む: 読めない番地か、全画面の、測っていない説明か窓なら `End`
/// - 後: 受ける説明は段取り、拒む説明は答え @test(sake::guests dxgilegacy::the_default_host_matches_windows) @test(sake::guests d3d10chain::the_default_host_matches_windows)
pub(super) fn legacy_plan(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, desc: u32) -> Result<Result<Chain, u32>, End> {
    let words: [u32; 15] = abi::read_value(ctx.process(), ctx.env(), Va::new(desc)).or_unsupported(api, D3d11Case::BadPointer)?;
    let Legacy { window, desc, full } = legacy(words);
    let planned = if window == 0 {
        Err(Flaw::Early(INVALID_CALL))
    } else {
        if full[4] != 1 {
            return Err(unsupported(api, D3d11CoreCase::ChainFullscreen));
        }
        let (WindowFace::Hidden(client) | WindowFace::Shown(client)) = needs::window_face(ctx, Hwnd(window)).ok_or(unsupported(api, D3d11CoreCase::ChainWindow))?;
        settled(desc, ALPHA_IGNORE, client).map_err(|halt| ended(api, halt))?
    };
    Ok(match planned {
        Ok(desc) => Ok(Chain { window: sake_winapi::args::Hwnd(window), desc, full, presents: 0 }),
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
pub(super) fn planned_chain(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, made: Id, planned: Option<Chain>) -> Result<Option<u32>, End> {
    let Some(chain) = planned else { return Ok(None) };
    let Ok(buffer) = back(&chain.desc).map_err(|halt| ended(api, halt))? else { return Err(unsupported(api, D3d11Case::HugeChain)) };
    found_chain(ctx, made, Box::new(chain), Box::new(buffer)).map(Some)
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
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
pub(super) fn open(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, asked: Asked, outs: Outs, desc: u32) -> Result<Reply, End> {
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
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, Dxgi>, (adapter, kind, software, flags, levels, count, sdk, device, level, context): (ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va)) -> Result<Reply, End> {
    let asked = Asked { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, levels: (levels, count), sdk: sdk.0 };
    let outs = Outs { device: device.get(), level: level.get(), context: context.get(), chain: 0 };
    open(ctx, "D3D11CreateDevice", asked, outs, 0)
}

/// D3D11CreateDeviceAndSwapChain。
///
/// # 契約
/// - 拒む: [`open`] の拒むもの
/// - 後: [`open`] の答え @test(sake::guests dxgilegacy::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn create_device_and_swap_chain(ctx: &mut Ctx<'_, '_, Dxgi>, (adapter, kind, software, flags, levels, count, sdk, desc, chain, device, level, context): (ComObject, ValueType, Hinstance, Flags, Va, DataLength, Revision, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    let asked = Asked { adapter: adapter.0, kind: kind.0, software: software.0, flags: flags.0, levels: (levels, count), sdk: sdk.0 };
    let outs = Outs { device: device.get(), level: level.get(), context: context.get(), chain: chain.get() };
    open(ctx, "D3D11CreateDeviceAndSwapChain", asked, outs, desc.get())
}
