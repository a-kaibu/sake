//! 押した所の手順と、離れた後の段 (Windows 実機 guest/listmouse.golden・listdrag.golden)。

use sake_geom::Point;

use super::{Pushed, drag_code, notices};
use crate::cases::User32Case;
use crate::listview::act::{Act, Mouse, Press, Todo, phase_steps};
use crate::listview::keys::Listing;
use crate::listview::label;
use crate::listview::mouse::{self, Button, Clicked, Focusing};
use crate::listview::notice::{LVN_ITEMACTIVATE, Note};
use crate::listview::scroll::Width;
use crate::listview::state::{ListView, Pressing};

/// 押した所。
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    /// 点の下の項目 (無ければ `None`)。
    pub item: Option<u32>,
    /// 一覧がフォーカスを持つか。
    pub focused: bool,
    /// クライアントの高さ。
    pub height: u32,
    /// クライアントの左上の画面の座標。
    pub corner: Point<i32>,
}

/// 押した所の手順を返し、離れるのを待つなら離れた後の段を一覧に覚える。
///
/// # 契約
/// - 拒む: 下の端で一部だけ見える行 (先頭の行が動くかは測っていない) と、[`mouse::click`] の測っていない形は `ListItemForm`
/// - 後: フォーカスと選びの手順、捕まえ、知らせの順 @test(a_click_on_nothing_waits_or_tells) @test(sake::guests listclick::the_default_host_matches_windows)
pub fn clicked(list: &mut ListView, Spot { item, focused, height, corner }: Spot, pressed: Mouse) -> Result<Vec<Todo>, User32Case> {
    let Mouse { x: at_x, y: at_y, right, double, held } = pressed;
    let refused = User32Case::ListItemForm;
    let view = list.view(height);
    if item.is_some_and(|at| mouse::partly_seen(at, view)) {
        return Err(refused);
    }
    let states = list.states();
    let button = if right { Button::Right } else { Button::Left };
    let found = mouse::click(Listing { states: &states, mark: list.mark, single: list.single, view }, Clicked { item, button, double, held, focused }).ok_or(refused)?;
    list.mark = found.mark;
    let (index, subitem) = if let Some(index) = item {
        (index, 0)
    } else {
        let mut widths = Vec::new();
        for column in &list.columns {
            widths.push(Width(column.width));
        }
        let missed = label::missed(i32::from(at_x), &widths).ok_or(refused)?;
        (u32::MAX, i16::try_from(missed).map_err(|_| refused)?)
    };
    let flags = mouse::key_flags(held);
    let mut tail = phase_steps(found.after);
    if let Some(old) = found.settle {
        tail.push(Todo::Then(Act::Press(Press::Settle(old))));
    }
    if found.focus == Focusing::After {
        tail.push(Todo::Then(Act::Press(Press::TakeFocus)));
    }
    let screen = mouse::on_screen(corner, Point { x: at_x, y: at_y });
    if found.tells {
        let notices = notices(Pushed { right, double }, item.is_some());
        tail.push(Todo::Notify { note: Note::Clicked { code: notices.click, item: index, subitem, x: at_x, y: at_y, flags }, answer: notices.menu });
        if notices.menu {
            tail.push(Todo::Then(Act::Press(Press::Context { x: screen.x, y: screen.y })));
        }
        if notices.activate {
            tail.push(Todo::Notify { note: Note::Clicked { code: LVN_ITEMACTIVATE, item: index, subitem, x: at_x, y: at_y, flags }, answer: false });
        }
    }
    let drag = found.drag.map(|phases| {
        let mut after = phase_steps(phases);
        after.push(Todo::Notify { note: Note::Dragging { code: drag_code(right), item: index, x: at_x, y: at_y }, answer: false });
        after
    });
    let mut out = Vec::new();
    if found.focus == Focusing::Before {
        out.push(Todo::Then(Act::Press(Press::TakeFocus)));
    }
    out.extend(phase_steps(found.before));
    if found.waits {
        list.pressing = Some(Pressing { x: screen.x, y: screen.y, rest: tail, right, drag });
        out.push(Todo::Then(Act::Press(Press::Capture)));
    } else {
        out.append(&mut tail);
    }
    Ok(out)
}
