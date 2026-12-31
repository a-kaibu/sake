//! ドライバーのある機械の固定機能の標本 (guest/gl2round.golden)。互換パックは Direct3D の上で描くので、
//! 線形の混ぜ・段の選び方・端の扱いは画素の段の標本と同じ規則になる。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_raster::shading::paint::Picture;
use sake_raster::shading::texture::{Reach, Reduction, Sampler};

use crate::texture::level::{Keep, Level};
use crate::texture::object::{Grow, Params, Step, Wrap};
use crate::texture::palette::Palette;

/// 固定機能の一つの単位が引くテクスチャ。
#[derive(Clone, Debug)]
pub struct Direct {
    picture: Picture,
    /// 横と縦の座標を 0 から 1 に止めるか (線形に混ぜる GL_CLAMP は、止めた座標で縁の色と混ぜる)。
    stopped: [bool; 2],
    /// 縦の座標を使わない一次元のものか。
    line: bool,
}

impl Direct {
    /// 段の並び `levels` (大きい順) を見つけ方 `params` で引くもの。
    ///
    /// # 契約
    /// - 拒む: 8 ビットで持たない内部形式の段があるか、大きさが 16 ビットに入らなければ `None`
    /// - 後: 段の並びと見つけ方を持つ @test(sake::guests gl2round::the_default_host_matches_windows)
    #[must_use]
    pub fn new(levels: &[&Level], palette: Option<&Palette>, params: &Params, line: bool) -> Option<Direct> {
        let (step, mixed) = params.shrink.step();
        let grow = params.grow == Grow::Linear;
        let used = if step == Step::First { levels.get(..1)? } else { levels };
        let chain = used.iter().map(|level| octets(level, palette)).collect::<Option<Vec<_>>>()?;
        let smooth = grow || mixed;
        let reach = |wrap: Wrap| match wrap {
            Wrap::Repeat => Reach::Wrap,
            Wrap::Clamp if smooth => Reach::Border,
            Wrap::Clamp => Reach::Clamp,
        };
        let [across, up] = params.wrap;
        let sampler = Sampler { reduction: Reduction::Weighted, blends: [mixed, grow, step == Step::Two], reach: [reach(across), reach(up), Reach::Clamp], bias: 0.0, range: [0.0, f32::MAX], border: params.border, anisotropy: 1 };
        let stopped = params.wrap.map(|wrap| smooth && wrap == Wrap::Clamp);
        Some(Direct { picture: Picture::chain(chain, sampler), stopped, line })
    }

    /// 座標 `at` の色。`steps` は右と下の隣の画素との座標の差。
    ///
    /// # 契約
    /// - 後: 0 から 1 の四つの値 @test(sake::guests gl2round::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn sample(&self, at: [f32; 2], steps: [[f32; 2]; 2]) -> [f32; 4] {
        let [s, t] = at;
        let [across, up] = self.stopped;
        let s = if across { s.clamp(0.0, 1.0) } else { s };
        // 一次元のものは、一行の中ほどを引き、段は横の差だけで決まる。
        let t = match (self.line, up) {
            (true, _) => 0.5,
            (false, true) => t.clamp(0.0, 1.0),
            (false, false) => t,
        };
        let steps = if self.line { steps.map(|[s, _]| [s, 0.0]) } else { steps };
        self.picture.sample([s, t], steps)
    }
}

/// 段の縁を除いた画素の、下の行からの赤・緑・青・アルファのバイトと大きさ。
///
/// # 契約
/// - 拒む: 8 ビットで持たない内部形式と、16 ビットに入らない大きさは `None`
/// - 後: 行ごとの画素の並び @test(sake::guests gl2round::the_default_host_matches_windows)
pub(crate) fn octets(level: &Level, palette: Option<&Palette>) -> Option<(Vec<u8>, Size<u16>)> {
    let looks = level.looks();
    if looks.internal.keep != Keep::Bytes {
        return None;
    }
    let [wide, high] = looks.inner();
    let size = Size { width: u16::try_from(wide).ok()?, height: u16::try_from(high.max(1)).ok()? };
    let border = looks.border;
    let row_border = if high == 0 { 0 } else { border };
    let mut made = Vec::new();
    for row in 0..u32::from(size.height) {
        for column in 0..wide {
            let color = level.drawn(palette, column.saturating_add(border), row.saturating_add(row_border)).absent(Absent::PastEnd, [0.0; 4]);
            made.extend(color.map(crate::texture::level::byte));
        }
    }
    Some((made, size))
}
