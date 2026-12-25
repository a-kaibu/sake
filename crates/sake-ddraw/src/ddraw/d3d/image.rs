//! 描くテクスチャ: 段 0 の面の段と色表と、ステートの示す補間・端の扱い・演算。

use kome::ProcessId;

use sake::end::End;
use sake::win::Env;
use sake::win::api::unsupported;
use sake_raster::soft3d::stage::{Argument, Operation, Stage, Step};
use sake_raster::soft3d::texture::{Address, Between, Level, Texture, Within};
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
    stage: Stage,
    address: [Address; 2],
    magnified: Within,
    reduced: Within,
    between: Between,
    bias: f32,
    least: u32,
    perspective: bool,
    wound: [bool; 2],
    key: Option<u32>,
}

/// 段の、すぐ下の段の面。
fn below(ddraw: &Ddraw, api: &'static str, of: &Surface) -> Result<Option<u32>, End> {
    let (Chain::Whole { parts } | Chain::Part { parts }) = &of.chain else { return Ok(None) };
    let Some(next) = parts.last() else { return Ok(None) };
    let [upper, lower] = [of.plane, surface(ddraw, api, *next)?.plane];
    let half = |size: u32| (size >> 1).max(1);
    let smaller = upper.width().max(upper.height()) > 1 && lower.width() == half(upper.width()) && lower.height() == half(upper.height());
    Ok(smaller.then_some(*next))
}

/// 拡大か縮小の補間の番号 (D3DTEXTUREMAGFILTER・D3DTEXTUREMINFILTER)。
const fn within(filter: u32) -> Within {
    if filter == 1 { Within::Nearest } else { Within::Linear }
}

/// 端の扱いの番号 (D3DTEXTUREADDRESS)。`border` は縁の色。
const fn address(mode: u32, border: u32) -> Address {
    match mode {
        2 => Address::Mirror,
        3 => Address::Clamp,
        4 => Address::Border(border),
        _ => Address::Wrap,
    }
}

/// 8 ビットの番号の面の、項目ごとの赤・緑・青。
fn colors_of(ddraw: &Ddraw, api: &'static str, of: &Surface) -> Result<Vec<[u8; 3]>, End> {
    let refused = || unsupported(api, DdrawCase::DrawnTextureFormat);
    let Kind::Palette(table) = kind(ddraw, api, of.palette.ok_or_else(refused)?)? else { return Err(refused()) };
    let Entries::Colors(entries) = &table.entries else { return Err(refused()) };
    Ok(entries.iter().map(|[red, green, blue, _]| [*red, *green, *blue]).collect())
}

impl Image {
    /// 面 `core` を、段 0 のステート `tss` とレンダーステート `states` で貼るテクスチャとして読む。
    pub(super) fn read(process: ProcessId, env: &mut Env<'_>, api: &'static str, ddraw: &Ddraw, core: u32, (tss, states): (impl Fn(u32) -> u32, &[u32])) -> Result<Self, End> {
        let root = surface(ddraw, api, core)?;
        let format = root.format();
        if matches!(format, Format::Raw(_)) {
            return Err(unsupported(api, DdrawCase::DrawnTextureFormat));
        }
        let colors = if format == Format::Indexed8 { colors_of(ddraw, api, root)? } else { Vec::new() };
        let (magnified, reduced, least) = (within(tss(16)), within(tss(17)), tss(20));
        let between = match tss(18) {
            2 => Between::Nearest,
            3 => Between::Linear,
            // 実機: 段の間の補間が無くても、拡大と縮小の補間が違えば最も近い段を選ぶ (d3d7lean.golden の mix・d3d7edge.golden の none)。
            _ if magnified == reduced => Between::First,
            _ => Between::Nearest,
        };
        let mut bands = Vec::new();
        let mut next = Some(core);
        while let Some(id) = next {
            let level = surface(ddraw, api, id)?;
            bands.push((read_band(process, env, api, level, level.plane.bounds())?, level.plane));
            let enough = between == Between::First && u32::try_from(bands.len()).is_ok_and(|count| count > least);
            next = if enough { None } else { below(ddraw, api, level)? };
        }
        let held = |index: usize| states.get(index).is_some_and(|value| *value != 0);
        let wrap = states.get(128).map_or(0, |value| *value);
        let border = tss(15);
        let step = |operation: Operation, first: u32, second: u32| Step { operation, arguments: [Argument::of(first), Argument::of(second)] };
        Ok(Self {
            bands,
            format,
            colors,
            stage: Stage {
                color: step(Operation::of_color(tss(1)), tss(2), tss(3)),
                alpha: step(Operation::of_alpha(tss(4)), tss(5), tss(6)),
                factor: states.get(60).map_or(0, |value| *value),
            },
            address: [address(tss(13), border), address(tss(14), border)],
            magnified,
            reduced,
            between,
            bias: f32::from_bits(tss(19)),
            least,
            perspective: held(4),
            wound: [wrap & 1 != 0, wrap & 2 != 0],
            // 実機: COLORKEYENABLE (41) が立っていて面にキーがあるときだけ、合う画素は透ける (d3d7ckey.golden)。
            key: root.key.filter(|_| held(41)).map(|low| format.keyed(low)),
        })
    }

    /// 描くときの見え方。
    pub(super) fn texture(&self) -> Texture<'_> {
        let levels = self.bands.iter().map(|(band, plane)| Level { bytes: &band.bytes, plane: *plane }).collect();
        let Self { bands: _, format, colors, stage, address, magnified, reduced, between, bias, least, perspective, wound, key } = self;
        Texture { levels, format: *format, colors, stage: *stage, address: *address, magnified: *magnified, reduced: *reduced, between: *between, bias: *bias, least: *least, perspective: *perspective, wound: *wound, key: *key }
    }
}
