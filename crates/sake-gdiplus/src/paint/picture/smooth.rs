//! 双三次と高品質の補間の置き方を作る。

use sake_gdiplus_rules::paint::cubic::Cubic;
use sake_gdiplus_rules::paint::part::{Part, surrounded};
use sake_gdiplus_rules::paint::sample::Boxed;
use sake_gdiplus_rules::paint::stretch::{Kernel, Stretch};
use sake_geom::{Point, Size};

use super::placed::{Laying, Sampling};

/// 描く先と元の範囲。
#[derive(Clone, Copy)]
pub(super) struct Frame {
    /// 描く先 (装置の画素)。
    pub(super) dest: Boxed,
    /// 絵の大きさ。
    pub(super) picture: Size<u32>,
    /// 元の範囲の左上。
    pub(super) origin: Point<i32>,
    /// 元の範囲の大きさ。
    pub(super) extent: Size<u32>,
    /// 折り返しの指定があるか。
    pub(super) folded: bool,
}

/// 双三次か高品質の補間の置き方。測っていない形や伸び縮み、他の拾い方は `None`。
pub(super) fn smooth(sampling: Sampling, frame: Frame) -> Option<Laying> {
    let Frame { dest, picture, origin, extent, folded } = frame;
    let framed = origin != Point { x: 0, y: 0 } || extent != picture;
    let part = |radius| framed.then_some(Part { origin, height: extent.height, radius });
    let fits = |radius| !framed || surrounded(origin, extent, (picture, radius));
    match sampling {
        Sampling::Cubic => {
            let radius = Kernel::Cubic.radius();
            fits(radius).then(|| Laying::Cubic { cubic: Cubic { dest, source: extent }, part: part(radius) })
        }
        Sampling::Stretched(kernel) => {
            let stretch = Stretch { dest, source: extent, kernel, folded, framed };
            let radius = kernel.radius();
            (!stretch.unmeasured() && fits(radius)).then(|| Laying::Stretched { stretch, part: part(radius) })
        }
        Sampling::Nearest | Sampling::Bilinear => None,
    }
}
