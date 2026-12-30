//! 転送の矩形の切り取りと DDBLTFX の読み取り。

use super::*;

/// 転送先に付けたクリッパの矩形。
pub(in crate::ddraw) enum Clip {
    /// クリッパが無い。
    Free,
    /// 主面。クリッパのウィンドウで切るので、画面の外へ出る矩形も受ける (guest/ddclipfree.golden の beyond・outside)。
    Window,
    /// リストを決めていないクリッパ。
    Unlisted,
    /// リストの矩形。
    Listed(Vec<Rect>),
}

impl Clip {
    /// 転送先の矩形の指定 `wanted` (無ければ `bounds` の全体)。
    pub(in crate::ddraw) fn target(&self, plane: Plane, wanted: Option<Rect>) -> Option<Rect> {
        let to = wanted.absent(Absent::Omitted, plane.bounds());
        let fits = match self {
            Clip::Listed(_) | Clip::Window => !to.is_empty(),
            Clip::Free | Clip::Unlisted => plane.contains(to),
        };
        fits.then_some(to)
    }

    /// 写してよい矩形の列。
    pub(in crate::ddraw) fn rects(&self) -> Option<&[Rect]> {
        match self {
            Clip::Free | Clip::Window | Clip::Unlisted => None,
            Clip::Listed(rects) => Some(rects),
        }
    }
}

/// 面 `this` に付けたクリッパの矩形。
pub(in crate::ddraw) fn clip_of(ddraw: &Ddraw, api: &'static str, this: u32) -> Result<Clip, End> {
    let surface = surface(ddraw, api, this)?;
    if surface.is(DDSCAPS_PRIMARYSURFACE) && surface.backing.is_none() {
        return Ok(Clip::Window);
    }
    let Some(clipper) = surface.clipper else { return Ok(Clip::Free) };
    let Kind::Clipper(Clipper { hwnd: _, owner: _, list, pending: _ }) = kind(ddraw, api, clipper)? else { return Err(state("面のクリッパが無い")) };
    Ok(list.as_ref().map(|list| Clip::Listed(list.rects.clone())).absent(Absent::Unset, Clip::Unlisted))
}

/// Blt の旗を見る前の DDBLTFX の誤りを確かめ、DDBLTFX を読む。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`。[`REFUSED`] の旗、NULL でない違う大きさの DDBLTFX、DDBLTFX の要る旗 ([`needs_fx`]) に NULL は DDERR_INVALIDPARAMS
/// - 後: 番地の DDBLTFX。NULL なら全ての欄が 0 @test(sake::guests ddmix::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 引数を読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, u32, u32) -> Result<Result<BltFx, u32>, End>)]
pub(in crate::ddraw) fn read_fx(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, flags: u32, fx: u32) -> Result<Result<BltFx, u32>, End> {
    if flags & REFUSED != 0 {
        return Ok(Err(DDERR_INVALIDPARAMS));
    }
    if fx == 0 {
        return Ok(if needs_fx(flags) { Err(DDERR_INVALIDPARAMS) } else { Ok(BltFx::default()) });
    }
    if read_word(ctx, api, fx)? != FX_LEN {
        return Ok(Err(DDERR_INVALIDPARAMS));
    }
    Ok(Ok(BltFx::read(&read_in(ctx, api, fx, FX_LEN)?).ok_or(state("構造体の長さ"))?))
}

/// 転送先 `this` と転送元 `source` (NULL なら無し) の面。
///
/// # 契約
/// - 拒む: NULL でない番地が面でなければ `api` の `End`
/// - 後: 二つの面 @test(sake::guests ddunique::the_default_host_matches_windows)
pub(in crate::ddraw) fn ends<'a>(ddraw: &'a Ddraw, api: &'static str, this: ComObject, source: ComObject) -> Result<(&'a Surface, Option<&'a Surface>), End> {
    let target = surface(ddraw, api, this.0)?;
    Ok((target, if source.0 == 0 { None } else { Some(surface(ddraw, api, source.0)?) }))
}
