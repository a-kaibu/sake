//! Direct3D 10 の問い合わせと述語。
use super::*;

/// ID3D11Device::CreatePredicate。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: 隠れの条件 (旗は 0 か D3D11_QUERY_MISC_PREDICATEHINT) と流しのあふれの条件 (旗は 0) なら参照 1 の条件で S_OK、出力先が NULL なら作らず S_FALSE。旗が違えば NULL を書いて、種類が違えば書かずに E_INVALIDARG @test(sake::guests d3d11slots::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_predicate(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreatePredicate";
    let device = ctx.dll().device(API, this.0)?.0;
    let Some([kind, misc]) = words::<2>(ctx, API, desc.get())? else {
        return Err(unsupported(API, D3d11Case::BadPointer));
    };
    let most = match kind {
        5 => 1,
        7 => 0,
        _ => return Ok(Reply::Return(E_INVALIDARG)),
    };
    if misc > most {
        return failed(ctx, API, out.get(), Refused::Bad);
    }
    asked(ctx, API, device, [kind, misc], (out.get(), Face::Main))
}

/// ID3D10Device1::CreateQuery。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: [`creatable10`] の受ける説明なら D3D10 の面で S_OK、出力先が NULL なら S_FALSE、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_query10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::CreateQuery";
    let device = ctx.dll().device(API, this.0)?.0;
    let Some([kind, misc]) = words::<2>(ctx, API, desc.get())?.filter(|[kind, misc]| creatable10(Asked { kind: *kind, misc: *misc })) else {
        return failed(ctx, API, out.get(), Refused::Bad);
    };
    asked(ctx, API, device, [kind, misc], (out.get(), Face::D3d10Query))
}

/// ID3D10Device1::CreatePredicate。
///
/// # 契約
/// - 拒む: 装置でないか、読み書きできない番地なら `End`
/// - 後: [`predicable10`] の受ける説明なら D3D10 の面で S_OK、出力先が NULL なら S_FALSE、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_predicate10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::CreatePredicate";
    let device = ctx.dll().device(API, this.0)?.0;
    let Some([kind, misc]) = words::<2>(ctx, API, desc.get())?.filter(|[kind, misc]| predicable10(Asked { kind: *kind, misc: *misc })) else {
        return failed(ctx, API, out.get(), Refused::Bad);
    };
    asked(ctx, API, device, [kind, misc], (out.get(), Face::D3d10Query))
}

/// ID3D10Device1::CreateCounter — ソフトウェアの描画器は装置ごとの数え上げを持たない。
///
/// # 契約
/// - 拒む: 装置でないか、読めない番地なら `End`
/// - 後: どれも出力先に触らず、D3D10_COUNTER の番号は DXGI_ERROR_UNSUPPORTED、他と説明が NULL なら E_INVALIDARG @test(sake::guests d3d10objects::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn create_counter10(ctx: &mut Ctx<'_, '_, Dxgi>, (this, desc, _out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D10Device1::CreateCounter";
    ctx.dll().device(API, this.0)?;
    let known = words::<2>(ctx, API, desc.get())?.is_some_and(|[counter, _]| known_counter10(counter));
    Ok(Reply::Return(if known { UNSUPPORTED } else { E_INVALIDARG }))
}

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

/// ID3D10Asynchronous::GetDataSize。
///
/// # 契約
/// - 拒む: 問い合わせでなければ `End`
/// - 後: D3D10 の答えの大きさ @test(sake::guests d3d10objects::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn get_data_size10(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (_, query) = ctx.dll().query("ID3D10Asynchronous::GetDataSize", this.0)?;
    Ok(Reply::Return(size10(query.kind).ok_or(state("問い合わせの種類"))?))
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
