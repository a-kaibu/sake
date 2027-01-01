//! IDirect3DDevice7::Load と IDirect3DTexture2::Load: テクスチャの面を写し、写した先を画面へ見せるように頼む。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::Point;
use sake_raster::surface::plane::{Cell, Format};
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{BlitAsk, BlitTold, copy};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_INVALIDOBJECT, DDERR_INVALIDPARAMS, DDERR_NOPALETTEATTACHED, DDERR_NOTFOUND, DDERR_SURFACEBUSY, E_NOTIMPL};
use crate::creation::{DDSCAPS_TEXTURE, DDSCAPS2_CUBEMAP, DDSCAPS2_MIPMAPSUBLEVEL};
use crate::objects::Table;
use crate::planes::Chain;
use crate::quads::placed_at;
use crate::surface::Surface;

pub mod region;
#[cfg(test)]
mod tests;

use region::Region;

/// Load で揃えて写す、一つの段の面の組。
#[derive(Clone, Copy, Debug, Save)]
pub struct Pair {
    /// 行き先の面。
    pub to: u32,
    /// 源の面。
    pub from: u32,
}

/// `value` で終える。
const fn answer<N>(value: u32) -> Result<Step<BlitAsk, N>, Halt> {
    Ok(Step::Done(Answer::new(value)))
}

/// IDirect3DDevice7::Load。
///
/// 段は全て写す。段ごとの矩形は [`Region`]。源の段が行き先より多ければ、差の数だけ源の上の段を飛ばす (guest/ddloadxt.golden)。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、面でないポインタ、形式の違う面、画素のまとまりでも DXT でもない形式、下の段の矩形が面に
///   収まらない矩形と点、源の段が多いときの矩形か点、読めない引数は扱わない使い方
/// - 後: どちらかがテクスチャでない、源の段が少ないか上の面の大きさが違う、転送元の矩形が空か外、転送先が外なら
///   DDERR_INVALIDPARAMS。そうでなければ各段の矩形を写す。point/rect が NULL なら原点と面全体。flags は立体テクスチャでない面では
///   検査しない (実機: d3d7load.golden) @test(ddraw_texture_loads_need_textures) @test(sake::guests ddloadxt::the_default_host_matches_windows)
pub struct DeviceLoad;

impl Operation for DeviceLoad {
    type Args = (ComObject, ComObject, Va, ComObject, Va, Flags);
    type State<'a> = Surfaces<'a>;
    type Ask = BlitAsk;
    type Next = ();

    fn start(mut state: Surfaces<'_>, (this, dst, point, src, rect, _flags): Self::Args) -> Result<Step<BlitAsk, ()>, Halt> {
        state.table.any_device7(this.0)?;
        let target = state.table.surface(dst.0)?;
        let (dst_plane, dst_format, dst_texture) = (target.plane, target.described, target.is(DDSCAPS_TEXTURE));
        let source = state.table.surface(src.0)?;
        let (src_plane, src_format, src_texture) = (source.plane, source.described, source.is(DDSCAPS_TEXTURE));
        if !dst_texture || !src_texture {
            return answer(DDERR_INVALIDPARAMS);
        }
        let (targets, sources) = (state.table.levels(dst.0)?, state.table.levels(src.0)?);
        let skipped = sources.len().checked_sub(targets.len()).filter(|more| *more > 0 && src_plane.width() >= dst_plane.width());
        if skipped.is_none() && (sources.len() != targets.len() || dst_plane.width() != src_plane.width() || dst_plane.height() != src_plane.height()) {
            return answer(DDERR_INVALIDPARAMS);
        }
        let format = dst_plane.format();
        if !dst_format.same(&src_format) || !(format.is_flat() || matches!(format, Format::Raw(Cell::Block8 | Cell::Block16))) {
            return Err(Halt::Refused(DdrawCase::LoadMixedTextureFormats.into()));
        }
        // 源の段が多ければ、段の数の差だけ上の段を飛ばして、残りの段をそれぞれ左上へ写す。
        let copies = if let Some(more) = skipped {
            if rect.get() != 0 || point.get() != 0 {
                return Err(Halt::Refused(DdrawCase::OtherTextureLoad.into()));
            }
            let mut copies = Vec::new();
            for (to, from) in targets.into_iter().zip(sources.into_iter().skip(more)) {
                let (into, out_of) = (state.table.surface(to)?.plane, state.table.surface(from)?.plane);
                let region = Region { from: out_of.bounds(), at: Point { x: 0, y: 0 } };
                copies.push(((to, from), region.rects(out_of, into).ok_or(Halt::Refused(DdrawCase::OtherTextureLoad.into()))?));
            }
            copies
        } else {
            let from = state.rect(rect)?.absent(Absent::Omitted, src_plane.bounds());
            if !src_plane.contains(from) {
                return answer(DDERR_INVALIDPARAMS);
            }
            let at = if point.get() == 0 { [0, 0] } else { state.words::<2>(point)? };
            let [x, y] = at.map(u32::cast_signed);
            let at = Point { x, y };
            if !placed_at(at, &from).is_some_and(|to| dst_plane.contains(to)) {
                return answer(DDERR_INVALIDPARAMS);
            }
            let mut region = Region { from, at };
            let mut copies = Vec::new();
            for (to, from) in targets.into_iter().zip(sources) {
                let (into, out_of) = (state.table.surface(to)?.plane, state.table.surface(from)?.plane);
                // 収まらない段があると、Windows は行き先の面を Lock できなくする。
                let rects = region.rects(out_of, into).ok_or(Halt::Refused(DdrawCase::OtherTextureLoad.into()))?;
                copies.push(((to, from), rects));
                region = region.below();
            }
            copies
        };
        for (ends, rects) in copies {
            copy::load(&mut state, ends, rects)?;
        }
        Ok(Step::Ask(BlitAsk::Present(dst.0), ()))
    }

    fn resume(_: Surfaces<'_>, (): (), _: BlitTold) -> Result<Step<BlitAsk, ()>, Halt> {
        answer(DD_OK)
    }
}

impl Table {
    /// 面 `of` とその下の全ての段。
    fn levels(&self, of: u32) -> Result<Vec<u32>, Halt> {
        let mut levels = vec![of];
        let mut last = of;
        while let Some(next) = self.level_below(last)? {
            levels.push(next);
            last = next;
        }
        Ok(levels)
    }

    /// ミップマップの次の段。
    fn level_below(&self, of: u32) -> Result<Option<u32>, Halt> {
        let (Chain::Whole { parts } | Chain::Part { parts }) = &self.surface(of)?.chain else { return Ok(None) };
        for part in parts {
            if self.surface(*part)?.caps.caps2 & DDSCAPS2_MIPMAPSUBLEVEL != 0 {
                return Ok(Some(*part));
            }
        }
        Ok(None)
    }

    /// `pair` の段を写せない答え。写せるなら `None`。
    fn unloadable(&self, Pair { to, from }: Pair) -> Result<Option<u32>, Halt> {
        let (target, source) = (self.surface(to)?, self.surface(from)?);
        if [target, source].iter().any(|one| !one.locks.is_empty() || one.dc.is_some()) {
            return Ok(Some(DDERR_SURFACEBUSY));
        }
        let block = |surface: &Surface| matches!(surface.plane.format(), Format::Raw(Cell::Block8 | Cell::Block16));
        let refused = || Halt::Refused(DdrawCase::BlockFormatTransfer.into());
        if !target.described.same(&source.described) {
            // DXT への変換は、Windows は E_NOTIMPL でなく圧縮し直す (guest/ddtexdxt.golden)。
            return if block(target) || block(source) { Err(refused()) } else { Ok(Some(E_NOTIMPL)) };
        }
        if !target.is(DDSCAPS_TEXTURE) || !source.is(DDSCAPS_TEXTURE) || [target, source].iter().any(|one| one.caps.caps2 & DDSCAPS2_CUBEMAP != 0) {
            return Err(Halt::Refused(DdrawCase::OtherTextureLoad.into()));
        }
        // DXT は同じ大きさなら塊のまま写る。大きさの違う DXT は圧縮し直される。
        if !(target.format().is_flat() || block(target) && target.plane.bounds() == source.plane.bounds()) {
            return Err(refused());
        }
        Ok((source.palette.is_some() && target.palette.is_none()).then_some(DDERR_NOPALETTEATTACHED))
    }
}

type Loaded = Result<Step<BlitAsk, Pair>, Halt>;

/// 一つの段を写す。色表を持つ面どうしなら項目を写し、転送元の色のキーがあれば移す。
fn level(mut state: Surfaces<'_>, pair: Pair) -> Loaded {
    if let Some(value) = state.table.unloadable(pair)? {
        return answer(value);
    }
    copied(&mut state, pair)?;
    Ok(Step::Ask(BlitAsk::Present(pair.to), pair))
}

/// 写せると確かめた段を写す。
fn copied(state: &mut Surfaces<'_>, pair: Pair) -> Result<(), Halt> {
    let (target, source) = (state.table.surface(pair.to)?, state.table.surface(pair.from)?);
    let (palettes, key, rects) = (source.palette.zip(target.palette), source.key, (source.plane.bounds(), target.plane.bounds()));
    let entries = match palettes {
        Some((held, palette)) => Some((palette, state.table.palette_mut(held)?.entries.clone())),
        None => None,
    };
    copy::load(state, (pair.to, pair.from), rects)?;
    if let Some((palette, entries)) = entries {
        state.table.palette_mut(palette)?.entries = entries;
    }
    if key.is_some() {
        state.table.surface_mut(pair.to)?.key = key;
    }
    Ok(())
}

/// 実行バッファの TEXTURELOAD: [`TextureLoad`] と同じに段ごとに写し、答えを返す。テクスチャは画面に出ないので見せない。
///
/// # Errors
///
/// [`TextureLoad`] が扱わない面なら扱わない使い方。
pub fn load_texture(state: &mut Surfaces<'_>, mut pair: Pair) -> Result<u32, Halt> {
    loop {
        if let Some(value) = state.table.unloadable(pair)? {
            return Ok(value);
        }
        copied(state, pair)?;
        let Some(from) = state.table.level_below(pair.from)? else { return Ok(DD_OK) };
        let Some(to) = state.table.level_below(pair.to)? else { return Ok(DDERR_NOTFOUND) };
        pair = Pair { to, from };
    }
}

/// IDirect3DTexture2::Load。段ごとに、転送元の面全体を転送先の面全体へ拡大か縮小して写す。
///
/// # 契約
/// - 拒む: テクスチャでない面、キューブマップ、ブロック圧縮の形式は扱わない使い方
/// - 後: NULL は DDERR_INVALIDOBJECT。段ごとに、開いているか Lock している面は DDERR_SURFACEBUSY、形式が違えば E_NOTIMPL、転送元だけが色表を持てば DDERR_NOPALETTEATTACHED。
///   転送元に次の段があって転送先に無ければ、そこまでを写して DDERR_NOTFOUND。他は DD_OK @test(ddraw_texture_loads_need_textures) @test(sake::guests d3d6load::the_default_host_matches_windows)
pub struct TextureLoad;

impl Operation for TextureLoad {
    type Args = (ComObject, ComObject);
    type State<'a> = Surfaces<'a>;
    type Ask = BlitAsk;
    type Next = Pair;

    fn start(state: Surfaces<'_>, (this, source): Self::Args) -> Loaded {
        if source.0 == 0 {
            return answer(DDERR_INVALIDOBJECT);
        }
        let pair = Pair { to: state.table.core_of(this.0), from: state.table.core_of(source.0) };
        level(state, pair)
    }

    fn resume(state: Surfaces<'_>, pair: Pair, _: BlitTold) -> Loaded {
        let Some(from) = state.table.level_below(pair.from)? else { return answer(DD_OK) };
        let Some(to) = state.table.level_below(pair.to)? else { return answer(DDERR_NOTFOUND) };
        level(state, Pair { to, from })
    }
}
