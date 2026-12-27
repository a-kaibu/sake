//! 範囲を持つ部品 (スライダー・`NSLevelIndicator`・進み具合の棒) のメソッドの表。

use super::{Assembly, ButtonSetting, Method, Methods, Range, Setting, View, methods};

/// `assembly` にメソッドの呼び口を置いて、スライダー、`NSLevelIndicator`、進み具合の棒の表を返す。
pub(super) fn tables(assembly: &mut Assembly) -> [Methods; 3] {
    let range = |assembly: &mut Assembly, method| assembly.ask(Method::Range(method));
    let slider = methods([
        (b"doubleValue", range(assembly, Range::Value)),
        (b"setDoubleValue:", range(assembly, Range::SetValue)),
        (b"intValue", range(assembly, Range::Whole)),
        (b"minValue", range(assembly, Range::Low)),
        (b"maxValue", range(assembly, Range::High)),
        (b"setMinValue:", range(assembly, Range::SetLow)),
        (b"setMaxValue:", range(assembly, Range::SetHigh)),
        (b"numberOfTickMarks", range(assembly, Range::Ticks)),
        (b"setNumberOfTickMarks:", range(assembly, Range::SetTicks)),
        (b"setAllowsTickMarkValuesOnly:", range(assembly, Range::SetOnlyTicks)),
        (b"setTarget:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Target))))),
        (b"setAction:", assembly.ask(Method::View(View::Set(Setting::Button(ButtonSetting::Action))))),
    ]);
    let level = methods([
        (b"doubleValue", range(assembly, Range::Value)),
        (b"setDoubleValue:", range(assembly, Range::SetValue)),
        (b"intValue", range(assembly, Range::Whole)),
        (b"minValue", range(assembly, Range::Low)),
        (b"maxValue", range(assembly, Range::High)),
        (b"setMinValue:", range(assembly, Range::SetLow)),
        (b"setMaxValue:", range(assembly, Range::SetHigh)),
        (b"levelIndicatorStyle", range(assembly, Range::Style)),
        (b"setLevelIndicatorStyle:", range(assembly, Range::SetStyle)),
    ]);
    let indicator = methods([
        (b"doubleValue", range(assembly, Range::Value)),
        (b"setDoubleValue:", range(assembly, Range::SetValue)),
        (b"minValue", range(assembly, Range::Low)),
        (b"maxValue", range(assembly, Range::High)),
        (b"setMinValue:", range(assembly, Range::SetLow)),
        (b"setMaxValue:", range(assembly, Range::SetHigh)),
        (b"style", range(assembly, Range::Style)),
        (b"setStyle:", range(assembly, Range::SetStyle)),
        (b"isIndeterminate", range(assembly, Range::IsIndeterminate)),
        (b"setIndeterminate:", range(assembly, Range::SetIndeterminate)),
        (b"incrementBy:", range(assembly, Range::Increment)),
        (b"startAnimation:", range(assembly, Range::Start)),
        (b"stopAnimation:", range(assembly, Range::Stop)),
    ]);
    [slider, level, indicator]
}
