//! テンプレートの項目のシステムのクラスの子を置く形 (Windows 実機 guest/dialog.golden)。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, OrAbsent};

use crate::control::kind::{Kind, combo_edit_style, created_size};
use crate::control::style::{COMBO_EDIT_MARGIN, COMBO_EXTRA_HEIGHT, SS_CENTERIMAGE};
use crate::control::{Plan, SystemClass};
use crate::bar::SM_CXVSCROLL;
use crate::dialog::child_edge;
use crate::icon::static_extent;
use crate::insets::{inset, placed, shifted, trimmed};
use crate::template::Styles;

/// WS_EX_NOPARENTNOTIFY。
pub const WS_EX_NOPARENTNOTIFY: u32 = 0x0000_0004;

/// 子を置くのに要るもの。
#[derive(Clone, Debug)]
pub struct Item {
    /// 項目から作る形。
    pub plan: Plan,
    /// ダイアログの単位から換えた位置と大きさ (画素)。
    pub pixels: [i32; 4],
    /// ダイアログの単位の基準の縦 (コンボボックスの高さ)。
    pub down: i32,
    /// ダイアログのクライアントの左上。
    pub origin: Point<i32>,
    /// アイコンの Static の引いたアイコン (無ければ 0)。
    pub icon: u32,
}

/// 子を置く形。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laid {
    /// クラス。
    pub class: SystemClass,
    /// 種類 (コンボボックスは閉じた高さと開く高さを持つ)。
    pub kind: Kind,
    /// 様式。
    pub style: u32,
    /// 拡張の様式 (WS_EX_NOPARENTNOTIFY を足したもの)。
    pub ex_style: u32,
    /// ウィンドウの長方形 (画面の座標)。
    pub window: Rect<i32>,
    /// クライアントの長方形 (画面の座標)。
    pub client: Rect<i32>,
}

/// 項目の子を置く形。
///
/// # 契約
/// - 後: コンボボックスの高さは基準の単位の縦に [`COMBO_EXTRA_HEIGHT`] を足したもので、項目の高さは開く一覧の高さ。アイコンがあって
///   SS_CENTERIMAGE の無い Static はアイコンと枠の大きさ @test(a_combo_box_is_closed_by_the_unit) @test(an_icon_takes_its_own_size)
#[must_use]
pub fn laid(item: Item) -> Laid {
    let Item { plan, pixels: [x, y, cx, cy], down, origin, icon } = item;
    let Size { width, height } = created_size(&plan.kind, Size { width: cx, height: cy });
    let ex_style = plan.ex_style | WS_EX_NOPARENTNOTIFY;
    let edge = child_edge(Styles { style: plan.style, ex_style });
    let (height, kind) = match plan.kind {
        Kind::IconStatic { .. } => (height, Kind::IconStatic { icon }),
        Kind::ComboBox { list, .. } => (down.saturating_add(COMBO_EXTRA_HEIGHT), Kind::ComboBox { list, dropped: height }),
        // 一覧は、行がちょうど入る高さに詰める。
        Kind::ListBox { mut state } => {
            state.height = down.max(0).unsigned_abs();
            (whole_lines(height, Lines { edges: edge.saturating_mul(2), line: down }), Kind::ListBox { state })
        }
        other @ (Kind::MessageText
        | Kind::TextStatic
        | Kind::ImageStatic { .. }
        | Kind::EtchedStatic { .. }
        | Kind::FrameStatic
        | Kind::PushButton { .. }
        | Kind::OwnerButton
        | Kind::CheckBox { .. }
        | Kind::GroupBox
        | Kind::Edit { .. }
        | Kind::Progress { .. }
        | Kind::ThemedProgress { .. }
        | Kind::RichEdit { .. }
        | Kind::ScrollBar { .. }) => (height, other),
    };
    let own = (icon != 0 && plan.style & SS_CENTERIMAGE == 0).then(|| static_extent(edge));
    let window = placed(shifted(origin, Point { x, y }), own.absent(Absent::Declined, Size { width, height }));
    Laid { class: plan.class, kind, style: plan.style, ex_style, window, client: inset(window, edge) }
}

/// 一覧の上下の枠の幅の和と、一行の高さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lines {
    /// 上下の枠の幅の和。
    pub edges: i32,
    /// 一行の高さ。
    pub line: i32,
}

/// 高さ `height` の一覧を、上下の枠の内側に行がちょうど入る高さにしたもの。
///
/// # 契約
/// - 後: `height` 以下で、枠と行の整数倍の和。行より低ければそのまま @test(a_list_box_holds_whole_lines)
#[must_use]
pub fn whole_lines(height: i32, Lines { edges, line }: Lines) -> i32 {
    let inside = height.saturating_sub(edges);
    match inside.checked_rem(line).filter(|_| inside >= line) {
        Some(over) => height.saturating_sub(over),
        None => height,
    }
}

/// コンボボックスの中の Edit の長方形と様式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComboEdit {
    /// 長方形 (画面の座標。クライアントも同じ)。
    pub at: Rect<i32>,
    /// 様式。
    pub style: u32,
}

/// コンボボックス `window` (様式 `style`) の中の Edit。
///
/// # 契約
/// - 後: 左と上と下を [`COMBO_EDIT_MARGIN`]、右を開くボタンの幅も足して詰めた長方形 @test(a_combo_edit_leaves_room_for_the_button)
#[must_use]
pub const fn combo_edit(Styles { style, .. }: Styles, window: Rect<i32>) -> ComboEdit {
    let margin = COMBO_EDIT_MARGIN;
    let right = margin.saturating_add(SM_CXVSCROLL);
    let at = trimmed(window, Rect { left: margin, top: margin, right, bottom: margin });
    ComboEdit { at, style: combo_edit_style(style) }
}
