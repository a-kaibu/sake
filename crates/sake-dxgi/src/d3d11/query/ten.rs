//! Direct3D 10 の問い合わせと述語。
use super::*;

/// ID3D10Asynchronous::Begin。
///
/// # 契約
/// - 拒む: 問い合わせでなければ `End`
/// - 後: 装置の直ちの文脈の Begin と同じ @test(sake::guests d3d10objects::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn begin10(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID3D10Asynchronous::Begin";
    let context = immediate(ctx, API, this.0)?;
    let (id, _) = ctx.dll().query(API, this.0)?;
    submit(ctx, API, context, Command::Begin(id))?;
    Ok(Reply::Return(0))
}

/// ID3D10Asynchronous::End。
///
/// # 契約
/// - 拒む: 問い合わせでなければ `End`
/// - 後: 装置の直ちの文脈の End と同じ @test(sake::guests d3d10objects::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn end10(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID3D10Asynchronous::End";
    let context = immediate(ctx, API, this.0)?;
    let (id, _) = ctx.dll().query(API, this.0)?;
    submit(ctx, API, context, Command::End(id))?;
    Ok(Reply::Return(0))
}

/// ID3D10Asynchronous::GetData。
///
/// # 契約
/// - 拒む: [`answered`] の拒むもの
/// - 後: D3D10 の大きさの答え @test(sake::guests d3d10objects::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, DataLength, Flags)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_data10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, len, flags): (ComObject, Va, DataLength, Flags)) -> Result<Reply, End> {
    answered(ctx, "ID3D10Asynchronous::GetData", this.0, (out, len.0, flags.0), true)
}

/// ID3D11DeviceContext::SetPredication。
///
/// # 契約
/// - 拒む: 文脈と条件でなければ `End`
/// - 後: 条件 (NULL なら空) と、描かない時の値が渡した語 @test(sake::guests d3d11slots::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Bool32)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn set_predication(ctx: &mut Ctx<'_, '_, Dxgi>, (this, predicate, value): (ComObject, ComObject, Bool32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::SetPredication";
    let context = ctx.dll().context(API, this.0)?;
    let new = if predicate.0 == 0 {
        None
    } else {
        let (id, query) = ctx.dll().query(API, predicate.0)?;
        if !query.predicate() {
            return Err(unsupported(API, D3d11Case::NotQuery));
        }
        Some(id)
    };
    ctx.dll_mut().pipeline_mut(context)?.expected = value.0;
    attach(ctx, context, Slot::Condition, new)?;
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::GetPredication。
///
/// # 契約
/// - 拒む: 文脈でないか、書けない出力先なら `End`
/// - 後: NULL でない出力先に、条件 (参照を一つ増やす) か NULL と、描かない時の値を書く @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_predication(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out, value): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::GetPredication";
    let context = ctx.dll().context(API, this.0)?;
    hand(ctx, API, context, Slot::Condition, out.get())?;
    if value.get() != 0 {
        let known = ctx.dll().pipeline(context)?.expected;
        put(ctx, API, value.get(), &known.to_le_bytes())?;
    }
    Ok(Reply::Return(0))
}

/// 問い合わせの面 `this` の装置の直ちの文脈。
pub(super) fn immediate(ctx: &Ctx<'_, '_, Dxgi>, api: &'static str, this: u32) -> Result<Id, End> {
    let id = ctx.dll().id(api, this)?;
    ctx.dll().kept(ctx.dll().device_of(id)?)
}
