//! 描画の描く先。結び付いた色の見え方の全てと深さを、塗る面と中身の番号に直す。

use super::*;
use sake_d3d11_core::draw::{alpha_to_coverage, for_target, merge, pixels, surface};
use sake_d3d11_core::pipeline::TARGETS;
use sake_raster::shading::paint::{Coloring, Pixels};

/// 結び付いた色の描く先。
pub(super) struct Colored {
    /// 口の順の、書き方。
    pub(super) colors: Vec<Coloring>,
    /// 中身を持つ資源。`colors` の中身の番号はこの並びの中。
    pub(super) planes: Vec<Id>,
    /// 出力の 0 番のアルファから覆いを作るか。
    pub(super) alpha_coverage: bool,
}

impl Colored {
    /// 初めの色の描く先の面。
    pub(super) fn surface(&self) -> Option<Slab> {
        self.colors.first().map(|coloring| coloring.surface)
    }

    /// 標本を写すだけのシェーダーが端数を切り捨てる描く先か (guest/d3d11filterfine.golden)。
    pub(super) const fn truncating(&self) -> bool {
        matches!(self.colors.as_slice(), [only] if matches!(only.pixels, Pixels::Rgba | Pixels::Bgra) && only.merge.mixes.is_none() && only.merge.logic.is_none())
    }
}

/// 結び付いた色の描く先の全て。
///
/// # 契約
/// - 拒む: [`target`] の拒むものと、大きさの違う描く先と、確かめていない画素の並びか混ぜ方は `End`
/// - 後: 口の番号の順の書き方。同じ資源の面は一つの中身を分け持つ @test(sake::guests d3d11mrt::the_default_host_matches_windows)
pub(super) fn colored(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline<Id>) -> Result<Colored, End> {
    let refused = || unsupported(api, D3d11Case::DrawTarget);
    let unknown = || unsupported(api, D3d11Case::DrawState);
    let mut made = Colored { colors: Vec::new(), planes: Vec::new(), alpha_coverage: false };
    let blend = words(dxgi, pipeline, Slot::Blend, Class::Blend);
    made.alpha_coverage = blend.as_deref().is_some_and(alpha_to_coverage);
    for number in 0..TARGETS {
        let Some((id, surface, format)) = target(dxgi, api, pipeline, Slot::Target(number))? else { continue };
        if made.surface().is_some_and(|first| (first.width, first.height) != (surface.width, surface.height)) {
            return Err(refused());
        }
        let register = usize::try_from(number).map_err(|_| refused())?;
        let pixels = pixels(format).ok_or_else(refused)?;
        let own = blend.map(|blend| for_target(blend, register));
        let merge = merge(own.as_deref(), pipeline.factor, pipeline.mask, pixels).ok_or_else(unknown)?;
        if !made.planes.contains(&id) {
            made.planes.push(id);
        }
        let plane = made.planes.iter().position(|other| *other == id).ok_or_else(refused)?;
        made.colors.push(Coloring { register, plane, surface, pixels, merge });
    }
    Ok(made)
}

/// 資源 `id` が、面を一つだけ持つか。
///
/// # 契約
/// - 拒む: 資源でなければ `End`
/// - 後: 部分が一つで、奥行きが 1 なら真 @test(sake::guests d3d11draw::the_default_host_matches_windows)
pub(super) fn whole(dxgi: &Dxgi, id: Id) -> Result<bool, End> {
    let resource = dxgi.resource_of(id)?;
    Ok(resource.subs() == 1 && resource.levels.iter().all(|level| level.size[2] == 1))
}

/// 溜めた描く命令を持てる、資源の中身。
///
/// # 契約
/// - 拒む: 資源でないか、中身がゲストのメモリにあれば `End`
/// - 後: 今の中身の写し (分け持つだけ)
#[flux_rs::spec(fn(&Dxgi, &str, Id) -> Result<Contents, End>)]
pub(super) fn held(dxgi: &Dxgi, api: &'static str, id: Id) -> Result<Contents, End> {
    match &dxgi.resource_of(id)?.memory {
        Memory::Host(contents) => Ok(contents.clone()),
        Memory::Guest(_) => Err(unsupported(api, D3d11Case::DrawTarget)),
    }
}

/// 番 `slot` の資源の、塗る面と形。
///
/// # 契約
/// - 拒む: 2D かその枚の並びか立体の、標本が一つの見え方でなければ `End`
/// - 後: 結び付いた見え方の資源・面・形の番号。結び付いていないか、錠を持たない深さは `None` @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11keyeddraw::the_default_host_matches_windows) @test(sake::guests d3d11layers::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Dxgi, &str, &Pipeline<Id>, Slot) -> Result<Option<(Id, Slab, u32)>, End>)]
pub(super) fn target(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline<Id>, slot: Slot) -> Result<Option<(Id, Slab, u32)>, End> {
    let Some(id) = pipeline.at(slot).filter(|view| slot != Slot::Depth || !dxgi.view_locked_out(*view)) else { return Ok(None) };
    let View { resource: id, format, dimension, range, .. } = *dxgi.view_of(id).ok_or(state("描く先の見え方が無い"))?;
    let resource = dxgi.resource_of(id)?;
    let refused = || unsupported(api, D3d11Case::DrawTarget);
    // 幾何の段が無ければ、書くのは見え方の最初の枚 (立体は最初の奥行き) だけ (guest/d3d11layers.golden)。
    let (slice, z) = match dimension {
        Dimension::Plane | Dimension::Planes => (range.slices.0, 0),
        Dimension::Volume => (0, range.slices.0),
        Dimension::Elements | Dimension::Extended | Dimension::Line | Dimension::Lines | Dimension::Sampled | Dimension::Cube | Dimension::Cubes | Dimension::SampledArray => return Err(refused()),
    };
    if resource.samples != 1 {
        return Err(refused());
    }
    let part = resource.at(Subresource { level: range.mips.0, slice }).and_then(|part| part.deeper(z));
    Ok(Some((id, part.and_then(surface).ok_or_else(refused)?, format)))
}
