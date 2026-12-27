//! 描くテクスチャ: 段 0 の面の段と色表と、ステートの示す補間・端の扱い・演算。

use kome::ProcessId;

use sake::end::End;
use sake::win::Env;
use sake::win::api::unsupported;
use sake_ddraw_core::sampling::{Sampling, below as halved};
use sake_raster::soft3d::texture::{Level, Texture};
use sake_raster::surface::plane::{Format, Plane};

use super::super::api::{kind, surface};
use super::super::cases::DdrawCase;
use super::super::transfer::{Band, read_band};
use super::super::{Chain, Entries, Kind, Surface};
use crate::ddraw::Ddraw;

/// 読み出したテクスチャ。
pub(super) struct Image {
    bands: Vec<(Band, Plane)>,
    format: Format,
    colors: Vec<[u8; 3]>,
    sampling: Sampling,
    key: Option<u32>,
}

/// 段の、すぐ下の段の面。
fn below(ddraw: &Ddraw, api: &'static str, of: &Surface) -> Result<Option<u32>, End> {
    let (Chain::Whole { parts } | Chain::Part { parts }) = &of.chain else { return Ok(None) };
    let Some(next) = parts.last() else { return Ok(None) };
    let [upper, lower] = [of.plane, surface(ddraw, api, *next)?.plane];
    let smaller = halved([upper.width(), upper.height()], [lower.width(), lower.height()]);
    Ok(smaller.then_some(*next))
}

/// 8 ビットの番号の面の、項目ごとの赤・緑・青。
fn colors_of(ddraw: &Ddraw, api: &'static str, of: &Surface) -> Result<Vec<[u8; 3]>, End> {
    let refused = || unsupported(api, DdrawCase::DrawnTextureFormat);
    let Kind::Palette(table) = kind(ddraw, api, of.palette.ok_or_else(refused)?)? else { return Err(refused()) };
    let Entries::Colors(entries) = &table.entries else { return Err(refused()) };
    Ok(entries.iter().map(|[red, green, blue, _]| [*red, *green, *blue]).collect())
}

impl Image {
    /// 面 `core` を、段 0 のステート `tss` とレンダーステート `states` で貼るテクスチャとして読む。Direct3D 6 までの装置は
    /// `early` に、透明さを持たない形式のアルファを頂点のままにするかを渡す。
    pub(super) fn read(process: ProcessId, env: &mut Env<'_>, api: &'static str, ddraw: &Ddraw, core: u32, (tss, states, early): (impl Fn(u32) -> u32, &[u32], Option<bool>)) -> Result<Self, End> {
        let root = surface(ddraw, api, core)?;
        let format = root.format();
        if matches!(format, Format::Raw(_)) {
            return Err(unsupported(api, DdrawCase::DrawnTextureFormat));
        }
        let colors = if format == Format::Indexed8 { colors_of(ddraw, api, root)? } else { Vec::new() };
        let mut sampling = Sampling::of(&tss, states);
        if let Some(loose) = early {
            sampling.earlier(states, loose && matches!(format, Format::Rgb555 | Format::Rgb565 | Format::Rgb24 | Format::Rgb32 | Format::Indexed8));
        }
        let mut bands = Vec::new();
        let mut next = Some(core);
        while let Some(id) = next {
            let level = surface(ddraw, api, id)?;
            bands.push((read_band(process, env, api, (id, level), level.plane.bounds())?, level.plane));
            next = if sampling.enough(bands.len()) { None } else { below(ddraw, api, level)? };
        }
        Ok(Self {
            bands,
            format,
            colors,
            // 実機: COLORKEYENABLE (41) が立っていて面にキーがあるときだけ、合う画素は透ける (d3d7ckey.golden)。
            key: root.key.filter(|_| sampling.keyed).map(|low| format.keyed(low)),
            sampling,
        })
    }

    /// 描くときの見え方。
    pub(super) fn texture(&self) -> Texture<'_> {
        let levels = self.bands.iter().map(|(band, plane)| Level { bytes: &band.bytes, plane: *plane }).collect();
        let Self { bands: _, format, colors, sampling, key } = self;
        let Sampling { stage, address, magnified, reduced, between, bias, least, perspective, wound, keyed: _ } = *sampling;
        Texture { levels, format: *format, colors, stage, address, magnified, reduced, between, bias, least, perspective, wound, key: *key }
    }
}
