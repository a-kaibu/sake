//! IDWriteTextLayout の寸法と描画の方法。どれも [`super::begin`] で測ってから答える。

use sake_winapi::args::{ComObject, DataLength, SingleBits};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::types::{Asked, Got, Measurer, Then, Want};
use super::{begin, layout_of, resumed};

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 測ってから答える方法 `$name`。引数 `$args` から頼み `$asked` を作る。
macro_rules! measuring {
    ($(#[$about:meta])* $name:ident, $args:ty, |$pattern:pat_param| $asked:expr) => {
        $(#[$about])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Measurer<'a>;
            type Ask = Want;
            type Next = Then;

            fn start(measurer: Measurer<'_>, $pattern: $args) -> Result<Step<Want, Then>, Halt> {
                begin(measurer, $asked)
            }

            fn resume(measurer: Measurer<'_>, then: Then, got: Got) -> Result<Step<Want, Then>, Halt> {
                resumed(measurer, then, got)
            }
        }
    };
}

measuring!(
    /// IDWriteTextLayout::GetMetrics。
    ///
    /// 後: 全体の寸法を書いて S_OK。
    GetLayoutMetrics, (ComObject, Va), |(this, out)| Asked::Metrics { this: this.0, out: out.get() }
);

measuring!(
    /// IDWriteTextLayout2::GetMetrics。
    ///
    /// 後: 全体の寸法と、後ろの空白も含む高さ (高さと同じ) を書いて S_OK。
    GetLayoutMetrics1, (ComObject, Va), |(this, out)| Asked::Metrics1 { this: this.0, out: out.get() }
);

measuring!(
    /// IDWriteTextLayout::GetLineMetrics。
    ///
    /// 後: 行ごとの 6 語を書く。
    GetLineMetrics, (ComObject, Va, DataLength, Va), |(this, out, room, total)| Asked::Lines { this: this.0, out: out.get(), room: room.0, total: total.get(), more: false }
);

measuring!(
    /// IDWriteTextLayout3::GetLineMetrics。
    ///
    /// 後: 行ごとの 8 語を書く。
    GetLineMetrics1, (ComObject, Va, DataLength, Va), |(this, out, room, total)| Asked::Lines { this: this.0, out: out.get(), room: room.0, total: total.get(), more: true }
);

measuring!(
    /// IDWriteTextLayout::GetClusterMetrics。
    ///
    /// 後: まとまりごとの幅と長さと印を書く。
    GetClusterMetrics, (ComObject, Va, DataLength, Va), |(this, out, room, total)| Asked::Clusters { this: this.0, out: out.get(), room: room.0, total: total.get() }
);

/// IDWriteTextLayout::Draw。
///
/// 後: NULL の描き手は E_INVALIDARG。他は行の中のオブジェクトを測ってから描く。
pub struct Draw;

impl Operation for Draw {
    type Args = (ComObject, Va, ComObject, SingleBits, SingleBits);
    type State<'a> = Measurer<'a>;
    type Ask = Want;
    type Next = Then;

    fn start(measurer: Measurer<'_>, (this, context, renderer, x, y): Self::Args) -> Result<Step<Want, Then>, Halt> {
        layout_of(measurer.table, this.0)?;
        if renderer.0 == 0 {
            return Ok(Step::Done(Answer::new(E_INVALIDARG)));
        }
        begin(measurer, Asked::Draw { this: this.0, context: context.get(), renderer: renderer.0, origin: [x.0, y.0] })
    }

    fn resume(measurer: Measurer<'_>, then: Then, got: Got) -> Result<Step<Want, Then>, Halt> {
        resumed(measurer, then, got)
    }
}
