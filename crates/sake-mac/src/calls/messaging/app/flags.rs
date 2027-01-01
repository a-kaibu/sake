//! 部品の真偽の問いの答え。

use sake_mac_core::appkit::library::Flag;
use sake_mac_core::appkit::views::Kind;

use super::receiver;
use crate::calls::Stop;

/// 部品 `kind` の `flag`。測っていない組は名前を付けて止まる。
pub(super) const fn answer(flag: Flag, kind: &Kind) -> Result<bool, Stop> {
    match (flag, kind) {
        (Flag::Enabled, Kind::Field { .. } | Kind::Button { .. } | Kind::Combo { .. }) => Ok(true),
        (Flag::Editable | Flag::Selectable, Kind::Combo { list, .. }) => Ok(list.editable),
        (Flag::Editable, Kind::Field { style, .. }) => Ok(style.editable),
        (Flag::Selectable, Kind::Field { style, .. }) => Ok(style.selectable()),
        (Flag::Bezeled, Kind::Field { style, .. }) => Ok(style.bezeled),
        // (`isFlipped` を測ったのは素の部品だけで、スイッチの真偽は測っていない)
        (Flag::Flipped, Kind::View) => Ok(false),
        (Flag::Flipped, Kind::Field { .. } | Kind::Button { .. }) | (Flag::Enabled, Kind::View) | (Flag::Editable | Flag::Selectable | Flag::Bezeled, Kind::View | Kind::Button { .. }) | (Flag::Flipped | Flag::Bezeled, Kind::Combo { .. }) | (_, Kind::Box { .. } | Kind::Scroll { .. } | Kind::Tabs { .. } | Kind::Image { .. } | Kind::Switch { .. } | Kind::Slider { .. } | Kind::Bar { .. } | Kind::Text { .. } | Kind::Level { .. }) => Err(receiver()),
    }
}
