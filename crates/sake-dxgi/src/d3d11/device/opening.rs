//! Direct3D 10 と共通のデバイスの作り方。
use super::*;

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
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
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
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, Device) -> Result<(Id, Id), End>)]
pub(super) fn born(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, adapter: u32, device: Device) -> Result<(Id, Id), End> {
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
