//! 順番の無い見え方の結び付けと、初めの数え。
use super::*;

/// 渡された順番の無い見え方 `list` の、口 `start` から `count` 個。
///
/// # 契約
/// - 拒む: 見え方でない、64 個の口の外、読めない番地なら `End`
/// - 後: 口の番号と見え方の並び @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, (Index, DataLength, Va)) -> Result<Vec<(u32, Option<Seen<Id>>)>, End>)]
fn unordered(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, (start, count, list): (Index, DataLength, Va)) -> Result<Vec<(u32, Option<Seen<Id>>)>, End> {
    within(api, VIEWS, (start.0, count.0))?;
    let list = pointers(ctx, api, list.get(), count.0)?;
    let dxgi = ctx.dll();
    let mut slots = Vec::new();
    for (slot, this) in (start.0..VIEWS).zip(list) {
        slots.push((slot, chosen(dxgi, api, this, Role::Unordered)?));
    }
    Ok(slots)
}

/// 結び付ける順番の無い見え方 `slots` の隠れた数えを、`counts` の並びの値にする。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 数えの旗の付いた見え方の数えが渡した値。全ビット 1 の値と、並びが無いときは前のまま @test(sake::guests d3d11append::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中の見え方まで置き換えて止まる
fn recount(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, slots: &[(u32, Option<Seen<Id>>)], counts: Va) -> Result<(), End> {
    if counts.get() == 0 {
        return Ok(());
    }
    let values = pointers(ctx, api, counts.get(), sake_num::len32(slots.len()).absent(Absent::PastEnd, u32::MAX))?;
    for (seen, value) in slots.iter().zip(values) {
        if let (_, Some((view, held))) = seen
            && held.counted()
            && value != u32::MAX
        {
            submit(ctx, api, context, Command::Count { view: *view, value })?;
        }
    }
    Ok(())
}

/// ID3D11DeviceContext::OMSetRenderTargetsAndUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈と見え方でない、8 より多い描く先、64 個の口の外、読めない番地なら `End`
/// - 後: 描く先・深さ・順番の無い見え方の口が渡した物。D3D11_KEEP_* の数なら、その側は前のまま。同じ画素を見る二つがあれば何も変えない @test(sake::guests d3d11views::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn om_set_both(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, list, depth, start, many, views, counts): (ComObject, DataLength, Va, ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMSetRenderTargetsAndUnorderedAccessViews";
    let context = ctx.dll().context(API, this.0)?;
    let drawn = if count.0 == KEEP {
        None
    } else {
        let Some(drawn) = targets(ctx, API, (count, list, depth))? else {
            return Ok(Reply::Return(0));
        };
        Some(drawn)
    };
    let unordered = if many.0 == KEEP {
        None
    } else {
        let slots = unordered(ctx, API, (start, many, views))?;
        recount(ctx, API, context, &slots, counts)?;
        Some(slots)
    };
    output(ctx, context, drawn, unordered)
}

/// ID3D11DeviceContext::OMGetRenderTargetsAndUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈でない、8 より多い描く先、64 個の口の外、書けない出力先なら `End`
/// - 後: NULL でない出力先に、描く先・深さ・順番の無い見え方 (参照を一つずつ増やす) か NULL を書く @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, DataLength, Va, Va, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn om_get_both(ctx: &mut Ctx<'_, '_, Dxgi>, (this, count, targets, depth, start, many, views): (ComObject, DataLength, Va, Va, Index, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::OMGetRenderTargetsAndUnorderedAccessViews";
    within(API, VIEWS, (start.0, many.0))?;
    let context = targets_and_depth(ctx, API, (this, count, targets, depth))?;
    if views.get() != 0 {
        spread(ctx, API, context, (views.get(), many.0), |at| Slot::OutputView(Slots { start: start.0, count: 0 }.nth(at)))?;
    }
    Ok(Reply::Return(0))
}

/// ID3D11DeviceContext::CSSetUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈と順番の無い見え方でない、64 個の口の外、読めない番地なら `End`
/// - 後: 計算の段の口がその見え方。同じ画素を見る他の読む口と書く口は空になる。同じ画素を見る二つを渡せば何も変えない @test(sake::guests d3d11views::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_set_unordered_access_views(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, list, counts): (ComObject, Index, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::CSSetUnorderedAccessViews";
    let context = ctx.dll().context(API, this.0)?;
    let slots = unordered(ctx, API, (start, count, list))?;
    recount(ctx, API, context, &slots, counts)?;
    let dxgi = ctx.dll();
    let placed = dxgi.pipeline(context)?.compute(|id| dxgi.view_of(id), slots);
    settle(ctx, context, placed)
}

/// ID3D11DeviceContext::CSGetUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈でない、64 個の口の外、書けない出力先なら `End`
/// - 後: 口の見え方 (参照を一つずつ増やす) か NULL を並べて書く @test(sake::guests d3d11views::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Index, DataLength, Va)) -> Result<Reply, End>)]
pub(in crate::d3d11) fn cs_get_unordered_access_views(ctx: &mut Ctx<'_, '_, Dxgi>, (this, start, count, out): (ComObject, Index, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::CSGetUnorderedAccessViews";
    let context = ctx.dll().context(API, this.0)?;
    within(API, VIEWS, (start.0, count.0))?;
    spread(ctx, API, context, (out.get(), count.0), |at| Slot::ComputeView(Slots { start: start.0, count: 0 }.nth(at)))?;
    Ok(Reply::Return(0))
}
