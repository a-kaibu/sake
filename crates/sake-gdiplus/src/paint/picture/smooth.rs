//! 双三次と高品質の補間の置き方を作る。

use sake_gdiplus_rules::paint::cubic::Cubic;
use sake_gdiplus_rules::paint::part::{Cut, Part};
use sake_gdiplus_rules::paint::wrap::Wrap;
use sake_gdiplus_rules::paint::sample::{Boxed, Laid, whole_rect};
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
    /// 折り返しの指定。
    pub(super) wrap: Option<Wrap>,
}

/// 変換した後の描く先が整数の位置と大きさなら、その長方形。
pub(super) fn onto_pixels([along, upright]: [Laid; 2]) -> Option<Boxed> {
    let [x, y, width, height] = whole_rect([along.start, upright.start, along.length, upright.length])?;
    Some(Boxed { x, y, width, height })
}

/// 双三次か高品質の補間の置き方。測っていない形や伸び縮み、他の拾い方は `None`。
pub(super) fn smooth(sampling: Sampling, frame: Frame) -> Option<Laying> {
    let Frame { dest, picture, origin, extent, wrap } = frame;
    let framed = origin != Point { x: 0, y: 0 } || extent != picture;
    let part = |radius| framed.then_some(Part { origin, height: extent.height, radius, limit: picture.height });
    let measured = |kernel| !framed || Cut { origin, extent, picture }.measured(kernel, wrap);
    match sampling {
        Sampling::Cubic => measured(None).then(|| Laying::Cubic { cubic: Cubic { dest, source: extent }, part: part(Kernel::Cubic.radius()) }),
        Sampling::Stretched(kernel) => {
            let stretch = Stretch { dest, source: extent, kernel, folded: wrap.is_some(), framed };
            (!stretch.unmeasured() && measured(Some(kernel))).then(|| Laying::Stretched { stretch, part: part(kernel.radius()) })
        }
        Sampling::Nearest | Sampling::Bilinear => None,
    }
}
