//! 範囲を持つ部品 (スライダー・棒・`NSLevelIndicator`) を変える操作。

use super::{Kind, Screen};
use crate::appkit::range::{Amount, Ends, LevelStyle};

/// 範囲を持つ部品の持ち物を変える操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tuning {
    /// `setDoubleValue:`
    Value(Amount),
    /// `setMinValue:`
    Low(Amount),
    /// `setMaxValue:`
    High(Amount),
    /// `setNumberOfTickMarks:`
    Ticks(u32),
    /// `setAllowsTickMarkValuesOnly:`
    OnlyTicks(bool),
    /// `setIndeterminate:`
    Indeterminate(bool),
    /// `setLevelIndicatorStyle:`
    Style(LevelStyle),
    /// 進み具合の棒の `setStyle:` (回る形か)。
    Spinning(bool),
    /// `incrementBy:`
    Increment(Amount),
    /// `startAnimation:` と `stopAnimation:`
    Animate(bool),
}

impl Screen {
    /// `at` のスライダーか進み具合の棒を変える。その部品に無い操作と、測っていない値は `false`。
    ///
    /// # 契約
    /// - 拒む: スライダーでも棒でもない部品 @test(sake-mac-core appkit::views::tests::a_range_is_tuned_by_its_own_setters)
    /// - 後: 値の決まりは `range::Slider` と `range::Bar` @test(sake-mac-core appkit::views::tests::a_range_is_tuned_by_its_own_setters)
    pub fn tune(&mut self, at: u64, tuning: Tuning) -> bool {
        match self.views.get_mut(&at).map(|view| &mut view.kind) {
            Some(Kind::Slider { slider, .. }) => {
                let next = match tuning {
                    Tuning::Value(value) => slider.set(value),
                    Tuning::Low(low) => slider.with_ends(Ends { low, ..slider.ends() }),
                    Tuning::High(high) => slider.with_ends(Ends { high, ..slider.ends() }),
                    Tuning::Ticks(ticks) => slider.with_ticks(ticks),
                    Tuning::OnlyTicks(only) => slider.with_only_ticks(only),
                    Tuning::Indeterminate(_) | Tuning::Style(_) | Tuning::Spinning(_) | Tuning::Increment(_) | Tuning::Animate(_) => None,
                };
                next.map(|next| *slider = next).is_some()
            }
            Some(Kind::Bar { bar, animating }) => match tuning {
                Tuning::Value(value) => bar.set(value).map(|next| *bar = next).is_some(),
                Tuning::Increment(by) => bar.increment(by).map(|next| *bar = next).is_some(),
                Tuning::Low(low) => {
                    *bar = bar.with_ends(Ends { low, ..bar.ends() });
                    true
                }
                Tuning::High(high) => {
                    *bar = bar.with_ends(Ends { high, ..bar.ends() });
                    true
                }
                Tuning::Indeterminate(indeterminate) => {
                    bar.indeterminate = indeterminate;
                    true
                }
                Tuning::Spinning(spinning) => {
                    bar.spinning = spinning;
                    true
                }
                Tuning::Animate(on) => {
                    *animating = on;
                    true
                }
                Tuning::Ticks(_) | Tuning::OnlyTicks(_) | Tuning::Style(_) => false,
            },
            Some(Kind::Level { level }) => match tuning {
                Tuning::Value(value) => {
                    level.value = value;
                    true
                }
                Tuning::Low(low) => {
                    level.ends.low = low;
                    true
                }
                Tuning::High(high) => {
                    level.ends.high = high;
                    true
                }
                Tuning::Style(style) => {
                    level.style = style;
                    true
                }
                Tuning::Ticks(_) | Tuning::OnlyTicks(_) | Tuning::Indeterminate(_) | Tuning::Spinning(_) | Tuning::Increment(_) | Tuning::Animate(_) => false,
            },
            Some(Kind::View | Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Combo { .. } | Kind::Image { .. } | Kind::Field { .. } | Kind::Button { .. } | Kind::Switch { .. } | Kind::Text { .. }) | None => false,
        }
    }
}
