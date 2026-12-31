//! IDWriteTextLayout の寸法と描画の方法。どれも [`super::begin`] で測ってから答える。

use sake_winapi::args::{Bool32, ComObject, DataLength, SingleBits};
use sake_winapi::word_args;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::asked::Asked;
use super::types::{Got, Measurer, Then, Want};
use crate::cases::DwriteCase;
use super::{begin, layout_of, resumed};

word_args!(u32, |raw| raw;
    /// 文字列の中の UTF-16 の単位の位置。
    TextPosition,
    /// UTF-16 の単位の数。
    TextLength,
);

word_args!(bool, |raw| raw != 0;
    /// 後ろ側の端か (BOOL)。
    Trailing,
);

sake_winapi::portable_low!(TextPosition, TextLength, Trailing);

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

measuring!(
    /// IDWriteTextLayout::DetermineMinWidth。
    ///
    /// 後: 折り返しの要る最小の幅を書いて S_OK。
    DetermineMinWidth, (ComObject, Va), |(this, out)| Asked::MinWidth { this: this.0, out: out.get() }
);

measuring!(
    /// IDWriteTextLayout::GetOverhangMetrics。
    ///
    /// 後: インクと行の中のオブジェクトが箱からはみ出す長さ (左・上・右・下) を書いて S_OK。
    GetOverhangMetrics, (ComObject, Va), |(this, out)| Asked::Overhang { this: this.0, out: out.get() }
);

measuring!(
    /// IDWriteTextLayout::HitTestPoint。
    ///
    /// 後: 後ろ側かと中かと当たりを書いて S_OK。
    HitTestPoint, (ComObject, SingleBits, SingleBits, Va, Va, Va),
    |(this, x, y, trailing, inside, out)| Asked::Point { this: this.0, at: [x.0, y.0], flags: [trailing.get(), inside.get()], out: out.get() }
);

measuring!(
    /// IDWriteTextLayout::HitTestTextPosition。
    ///
    /// 後: 位置の点と当たりを書いて S_OK。
    HitTestTextPosition, (ComObject, TextPosition, Trailing, Va, Va, Va),
    |(this, at, trailing, x, y, out)| Asked::Position { this: this.0, at: at.0, trailing: trailing.0, point: [x.get(), y.get()], out: out.get() }
);

measuring!(
    /// IDWriteTextLayout::HitTestTextRange。
    ///
    /// 後: 範囲の当たりと数を書く。入れ物が足りなければ E_NOT_SUFFICIENT_BUFFER。
    HitTestTextRange, (ComObject, TextPosition, TextLength, SingleBits, SingleBits, Va, DataLength, Va),
    |(this, from, length, x, y, out, room, total)| Asked::Range { this: this.0, span: [from.0, length.0], origin: [x.0, y.0], out: out.get(), room: room.0, total: total.get() }
);

measuring!(
    /// 印の IDWriteInlineObject::GetMetrics。
    ///
    /// 後: 幅と、0 の高さ・基線・横倒しを書いて S_OK。
    GetSignMetrics, (ComObject, Va), |(this, out)| Asked::SignSize { this: this.0, out: out.get() }
);

measuring!(
    /// 印の IDWriteInlineObject::GetOverhangMetrics。
    ///
    /// 後: インクのはみ出し (左・上・右・下) を書いて S_OK。
    GetSignOverhang, (ComObject, Va), |(this, out)| Asked::SignOverhang { this: this.0, out: out.get() }
);

/// 印の IDWriteInlineObject::Draw。効果と向きの引数は使わない。
pub struct DrawSign;

impl Operation for DrawSign {
    type Args = (ComObject, Va, ComObject, SingleBits, SingleBits, Bool32, Bool32, Va);
    type State<'a> = Measurer<'a>;
    type Ask = Want;
    type Next = Then;

    fn start(measurer: Measurer<'_>, (this, context, renderer, x, y, _sideways, _leftward, _effect): Self::Args) -> Result<Step<Want, Then>, Halt> {
        if renderer.0 == 0 {
            return Err(Halt::Refused(DwriteCase::Unmeasured.into()));
        }
        begin(measurer, Asked::SignDraw { this: this.0, context: context.get(), renderer: renderer.0, origin: [x.0, y.0] })
    }

    fn resume(measurer: Measurer<'_>, then: Then, got: Got) -> Result<Step<Want, Then>, Halt> {
        // 続きはレイアウトの描画と同じ。
        Draw::resume(measurer, then, got)
    }
}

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
