//! テクスチャの段 0 の状態とレンダーステートが示す、読み方 (補間・端の扱い・演算) と、段の面の並び。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::soft3d::stage::{Argument, Operation, Stage, Step};
use sake_raster::soft3d::texture::{Address, Between, Within};

/// 画素を読む前に決まる、テクスチャの読み方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sampling {
    /// 色とアルファの演算と定数の色。
    pub stage: Stage,
    /// u と v の端の扱い。
    pub address: [Address; 2],
    /// 拡大の補間。
    pub magnified: Within,
    /// 縮小の補間。
    pub reduced: Within,
    /// 段の間の選び方。
    pub between: Between,
    /// 段の選びに足す値 (D3DTSS_MIPMAPLODBIAS)。
    pub bias: f32,
    /// 使う段の一番大きいものの番号 (D3DTSS_MAXMIPLEVEL)。
    pub least: u32,
    /// 遠近の補正をするか (TEXTUREPERSPECTIVE)。
    pub perspective: bool,
    /// u と v の巻き付き (D3DRENDERSTATE_WRAP0)。
    pub wound: [bool; 2],
    /// カラーキーで抜くか (COLORKEYENABLE)。
    pub keyed: bool,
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

impl Sampling {
    /// 段 0 の状態 `tss` とレンダーステート `states` の示す読み方。
    #[must_use]
    pub fn of(tss: impl Fn(u32) -> u32, states: &[u32]) -> Self {
        let (magnified, reduced) = (within(tss(16)), within(tss(17)));
        let between = match tss(18) {
            2 => Between::Nearest,
            3 => Between::Linear,
            // 実機: 段の間の補間が無くても、拡大と縮小の補間が違えば最も近い段を選ぶ (d3d7lean.golden の mix・d3d7edge.golden の none)。
            _ if magnified == reduced => Between::First,
            _ => Between::Nearest,
        };
        let state = |index: usize| states.get(index).copied().absent(Absent::PastEnd, 0);
        let wrap = state(128);
        let border = tss(15);
        let step = |operation: Operation, first: u32, second: u32| Step { operation, arguments: [Argument::of(first), Argument::of(second)] };
        Self {
            stage: Stage { color: step(Operation::of_color(tss(1)), tss(2), tss(3)), alpha: step(Operation::of_alpha(tss(4)), tss(5), tss(6)), factor: state(60) },
            address: [address(tss(13), border), address(tss(14), border)],
            magnified,
            reduced,
            between,
            bias: f32::from_bits(tss(19)),
            least: tss(20),
            perspective: state(4) != 0,
            wound: [wrap & 1 != 0, wrap & 2 != 0],
            keyed: state(41) != 0,
        }
    }

    /// Direct3D 6 までの装置の読み方へ直す。WRAPU (5) と WRAPV (6) でも巻き付く。`opaque` なら (混ぜ方が MODULATE で、
    /// テクスチャに透明さが無い)、アルファは頂点のまま。
    pub fn earlier(&mut self, states: &[u32], opaque: bool) {
        let [u, v] = self.wound;
        let set = |index: usize| states.get(index).is_some_and(|value| *value != 0);
        self.wound = [u || set(5), v || set(6)];
        if opaque {
            self.stage.alpha.operation = Operation::of_alpha(1);
        }
    }

    /// 段を `count` 枚読んだら、小さい段を読まなくてよいか。段を混ぜないときは、使う段までで足りる。
    #[must_use]
    pub fn enough(&self, count: usize) -> bool {
        self.between == Between::First && u32::try_from(count).is_ok_and(|count| count > self.least)
    }
}

/// 大きさ `lower` (幅・高さ) の面が、大きさ `upper` の面のすぐ下の段か。
#[must_use]
pub fn below(upper: [u32; 2], lower: [u32; 2]) -> bool {
    let half = |size: u32| (size >> 1).max(1);
    upper.into_iter().max().is_some_and(|size| size > 1) && lower == upper.map(half)
}

#[cfg(test)]
mod tests;
