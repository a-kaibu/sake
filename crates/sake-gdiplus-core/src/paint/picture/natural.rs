//! 大きさを省いて描く、画面と違う解像度の絵。置き方と行の色 (guest/gdipdpr.golden)。

use std::ops::Range;

use sake_geom::{Point, Size};
use sake_gdiplus_rules::paint::resampled::Resampled;
use sake_vector::real::Real;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{BILINEAR, NEAREST, Placed};
use super::placed::{Sampling, neighbors};
use crate::cases::GdiplusCase;
use sake_gdiplus_rules::paint::sample::{Blend, Boxed, Pair, whole_rect};

/// 大きさを省いた描き方の指定。
pub(super) struct Natural {
    /// 描く先の始まり。
    pub(super) at: (Real, Real),
    /// 解像度で決まる大きさ。
    pub(super) drawn: (Real, Real),
    /// 絵の画素の数。
    pub(super) source: Size<u32>,
    /// 補間の番号。
    pub(super) interpolation: u32,
}

impl Natural {
    /// 画素の対応と拾い方と描く長方形。
    ///
    /// # 契約
    /// - 拒む: 整数でない位置か、表せない大きさなら `ImageShape`、最近傍と双線形でない補間なら `ImageSampling`
    pub(super) fn lay(self) -> Result<(Resampled, Sampling, Boxed), GdiplusCase> {
        let Some([x, y, ..]) = whole_rect([self.at.0, self.at.1, Real::ZERO, Real::ZERO]) else { return Err(GdiplusCase::ImageShape) };
        let sampling = match self.interpolation {
            NEAREST => Sampling::Nearest,
            BILINEAR => Sampling::Bilinear,
            _ => return Err(GdiplusCase::ImageSampling),
        };
        let mapped = Resampled::new(Point { x, y }, [self.drawn.0, self.drawn.1], self.source).ok_or(GdiplusCase::ImageShape)?;
        let area = mapped.area().ok_or(GdiplusCase::ImageShape)?;
        Ok((mapped, sampling, area))
    }
}

impl Placed {
    /// 解像度に合わせて置く絵の行 `y` の色。絵の外は 0。
    ///
    /// # 契約
    /// - 拒む: 元の画素に触れられなければ `MemFault`
    /// - 失敗: 変えうる memory — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&Self, &mut Guest, Resampled, (u32, Range<u32>)) -> Result<Vec<u32>, Halt>)]
    pub(super) fn resampled(&self, memory: &mut Guest<'_>, mapped: Resampled, (y, columns): (u32, Range<u32>)) -> Result<Vec<u32>, Halt> {
        if self.sampling == Sampling::Nearest {
            let row = self.row(memory, mapped.nearest_row(y))?;
            return Ok(columns.map(|x| self.color(&row, mapped.nearest_column(x))).collect());
        }
        let Some(down) = mapped.blend_row(y) else { return Ok(columns.map(|_| 0).collect()) };
        let [above, below] = neighbors(down);
        let rows = [self.row(memory, above)?, self.row(memory, below)?];
        Ok(columns.map(|x| self.mixed(&rows, down, mapped.blend_column(x))).collect())
    }

    /// 上下の行 `rows` の、横の混ぜ方 `across` の二列を混ぜ、縦の `down` で混ぜた色。描く列の外は 0。
    pub(super) fn mixed(&self, rows: &[Vec<u8>; 2], down: Blend, across: Option<Blend>) -> u32 {
        let Some(across) = across else { return 0 };
        let [first, next] = rows.each_ref().map(|row| {
            let [first, next] = neighbors(across).map(|column| self.color(row, column));
            across.mix(Pair { first, next })
        });
        down.mix(Pair { first, next })
    }
}
