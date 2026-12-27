//! 描く先の結び付けと取り出し。
use super::*;

/// ポインタ `this` の、種類 `role` の見え方 (NULL と、錠を持たない資源の深さでない見え方は空)。
///
/// # 契約
/// - 拒む: 種類の違う見え方と、錠を持たない資源の順番の無い見え方は `End`
/// - 後: 見え方の番号と中身か `None` @test(sake::guests d3d11keyedbind::the_default_host_matches_windows)
pub(super) fn chosen(dxgi: &Dxgi, api: &'static str, this: u32, role: Role) -> Result<Option<Seen<Id>>, End> {
    if this == 0 {
        return Ok(None);
    }
    let (id, view) = dxgi.view(api, this, role)?;
    // 錠を持たない資源の見え方は、深さを除いて結べない (guest/d3d11keyedbind.golden)。順番の無い見え方は実機が返らない。
    if role != Role::Depth && dxgi.locked_out(view.resource) {
        return if role == Role::Unordered { Err(unsupported(api, D3d11Case::KeyedUnheld)) } else { Ok(None) };
    }
    Ok(Some((id, *view)))
}

/// 渡された描く先 `list` の `count` 個と深さ `depth`。
///
/// # 契約
/// - 拒む: 見え方でない、8 より多い描く先、書くのを止めた深さ、読めない番地なら `End`
/// - 後: 全ての描く先の口と深さの口の並びと、描く先の数。寸法か枚か標本の数の違う組は `None` @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (DataLength, Va, ComObject)) -> Result<Option<Targets<Id>>, End>)]
pub(super) fn targets(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (count, list, depth): (DataLength, Va, ComObject)) -> Result<Option<Targets<Id>>, End> {
    if count.0 > TARGETS {
        return Err(unsupported(api, D3d11Case::TargetCount));
    }
    let list = pointers(ctx, api, list.get(), count.0)?;
    let dxgi = ctx.dll();
    let slots = list.into_iter().map(|target| chosen(dxgi, api, target, Role::Target)).collect::<Result<Vec<_>, End>>()?;
    let depth = chosen(dxgi, api, depth.0, Role::Depth)?;
    let mut parts = Vec::new();
    for (_, view) in slots.iter().chain([&depth]).flatten() {
        parts.push((*view, dxgi.resource_of(view.resource)?));
    }
    match fit(&parts).ok_or(state("描く先の番が無い"))? {
        Fit::Together => Ok(Some(Targets { slots, depth, count: count.0 })),
        Fit::Differ => Ok(None),
        Fit::ReadOnly => Err(unsupported(api, D3d11Case::ReadOnlyDepth)),
    }
}

/// ID3D11DeviceContext::OMSetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈と見え方でない、8 より多い描く先、書くのを止めた深さの見え方、読めない番地なら `End`
/// - 後: 寸法か枚か標本の数の違う組と、同じ番を見る二つは何も変えない。他は渡さない口が空になり、描く先の番を見るシェーダの資源は口から外れる @test(sake::guests d3d11use::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn om_set_render_targets(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, list, depth): (ComObject, DataLength, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMSetRenderTargets";
    let context = ctx.dll().context(API, this.0)?;
    let Some(drawn) = targets(ctx, API, (count, list, depth))? else {
        return Ok(Reply::Return(0));
    };
    output(ctx, context, Some(drawn), Some(Vec::new()))
}

/// 描く先と深さの見え方を書く。文脈の番号を返す。
///
/// # 契約
/// - 拒む: 文脈でない、8 より多い描く先、書けない出力先なら `End`
/// - 後: NULL でない出力先に、描く先と深さの見え方 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (ComObject, DataLength, Va, Va)) -> Result<Id, End>)]
pub(super) fn targets_and_depth(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (this, count, targets, depth): (ComObject, DataLength, Va, Va)) -> Result<Id, End> {
    let context = ctx.dll().context(api, this.0)?;
    if count.0 > TARGETS {
        return Err(unsupported(api, D3d11Case::TargetCount));
    }
    if targets.get() != 0 {
        spread(ctx, api, context, (targets.get(), count.0), Slot::Target)?;
    }
    hand(ctx, api, context, Slot::Depth, depth.get())?;
    Ok(context)
}

/// ID3D11DeviceContext::OMGetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈でない、8 より多い描く先、書けない出力先なら `End`
/// - 後: 描く先と深さの見え方 (参照を一つずつ増やす) か NULL を書く。NULL の出力先には書かない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn om_get_render_targets(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, targets, depth): (ComObject, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMGetRenderTargets";
    targets_and_depth(ctx, API, (this, count, targets, depth))?;
    Ok(Reply::Return(0))
}
