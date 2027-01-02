//! IDirect3DDevice7 の光の並びと、色の源。
//!
//! 並びは据えた順で、灯す計算はこの順に足すので、順も状態のうちである。

use sake_num::by_byte;
use sake_raster::soft3d::light::Sources;
use sake_raster::fixed3d::Source;

/// 光の種類: 点光・スポット・方向光。
const SPOT: u32 = 2;
const DIRECTIONAL: u32 = 3;

/// 一つの番号の光。
pub type Lamp = (u32, [u32; 26], bool);

/// SetLight が E_INVALIDARG で断る光か: 方向が零の方向光と、theta が phi より大きいスポット (guest/d3d7light.golden)。
#[must_use]
pub fn refused(bits: &[u32; 26]) -> bool {
    let [kind, .., theta, phi] = *bits;
    let [_, _, _, _, _, _, _, _, _, _, _, _, _, _, _, _, x, y, z, ..] = *bits;
    (kind == DIRECTIONAL && x == 0 && y == 0 && z == 0) || (kind == SPOT && f32::from_bits(theta) > f32::from_bits(phi))
}

/// 番号 `index` の光を据え直す。灯っているかは変わらず、並びの最後に回る。
pub fn set(lamps: &mut Vec<Lamp>, index: u32, bits: [u32; 26]) {
    let lit = lit(lamps, index);
    lamps.retain(|(number, _, _)| *number != index);
    lamps.push((index, bits, lit));
}

/// 番号 `index` の光。据えていなければ `None`。
#[must_use]
pub fn get(lamps: &[Lamp], index: u32) -> Option<[u32; 26]> {
    lamps.iter().find(|(number, _, _)| *number == index).map(|(_, bits, _)| *bits)
}

/// 番号 `index` の光を灯すか消す。据えていない番号は、零の光として足す。
pub fn enable(lamps: &mut Vec<Lamp>, index: u32, on: bool) {
    if let Some(entry) = lamps.iter_mut().find(|(number, _, _)| *number == index) {
        entry.2 = on;
    } else {
        lamps.push((index, [0; 26], on));
    }
}

/// 番号 `index` の光が灯っているか。
#[must_use]
pub fn lit(lamps: &[Lamp], index: u32) -> bool {
    lamps.iter().any(|(number, _, lit)| *number == index && *lit)
}

/// 装置の状態と頂点の形から決まる色の源。
///
/// 色の源の状態 (145〜148) は、値が 1 なら頂点の拡散の色、2 なら鏡面の色。`fvf` にその色が無いか、COLORVERTEX (141) が
/// 無効なら材料 (guest/d3d7light.golden・guest/d3d7shine.golden)。
#[must_use]
pub fn sources(states: &[u32; 256], fvf: u32) -> Sources {
    let state = |at: u8| *by_byte(states, at);
    let colored = state(141) != 0;
    let source = |at: u8| match state(at) {
        1 if colored && fvf & 0x40 != 0 => Source::Diffuse,
        2 if colored && fvf & 0x80 != 0 => Source::Specular,
        _ => Source::Material,
    };
    Sources { diffuse: source(145), ambient: source(147), specular: source(146), emissive: source(148) }
}

#[cfg(test)]
mod tests;
