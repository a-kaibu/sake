//! チェック ボックスとラジオボタンの絵。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent};
use sake_raster::gdi::region::Area;
use sake_gdi32_core::look::Smoothing;

use crate::color::Color;
use super::{BOX, Draw, Ink, Label, Mark, Paints, Shown, Slack, UNDERLINE, middle, sunken, write, write_disabled};

/// 印の、箱の左上からの (列の始め, 列の終わり, 行)。
const MARK: [(i64, i64, i64); 9] = [(9, 10, 3), (8, 10, 4), (3, 4, 5), (7, 10, 5), (3, 5, 6), (6, 9, 6), (3, 8, 7), (4, 7, 8), (5, 6, 9)];

/// チェック ボックスとラジオボタン。
///
/// # 契約
/// - 後: `ops` の後ろに、背景・箱・印・文字・点線の並びを足した
pub(super) fn boxed<B: Copy>(ops: &mut Vec<Draw<B>>, whole: Area, label: &Label, paints: Paints<B>, (mark, shown, enabled, left): (Mark, Shown, bool, i64)) {
    let Shown { checked, pressed, focused } = shown;
    ops.push(Draw::Brush(whole, paints.brush));
    let top = middle(Slack { room: whole.bottom, size: BOX });
    let frame = Area { left: 0, top, right: BOX, bottom: top.saturating_add(BOX) };
    let inside = if enabled && !pressed { Color::Window } else { Color::Face3d };
    match mark {
        Mark::Tick => tick(ops, frame, inside, (checked == Some(true), enabled)),
        Mark::Dot => dot(ops, Point { x: frame.left, y: frame.top }, inside, (checked == Some(true), enabled)),
    }
    let at = Point { x: left, y: middle(Slack { room: whole.bottom, size: label.size.height.saturating_add(UNDERLINE) }) };
    if enabled {
        write(ops, label, at, Ink::Given(paints.text), Smoothing::Font);
    } else {
        write_disabled(ops, label, at);
    }
    // 空の文字のラジオボタンは点線も描かない。
    if focused && !(mark == Mark::Dot && label.text.is_empty()) {
        let around = Area { left: left.saturating_sub(1), top: at.y.saturating_sub(1), right: left.saturating_add(label.size.width).saturating_add(1), bottom: at.y.saturating_add(label.size.height).saturating_add(2) };
        ops.push(Draw::Dots(around.intersect(whole), Ink::System(Color::Face3d)));
    }
}

/// チェック ボックスの箱と印。
///
/// # 契約
/// - 後: `ops` の後ろに、内の塗り・縁・`checked` なら印の行を足した
fn tick<B>(ops: &mut Vec<Draw<B>>, frame: Area, inside: Color, (checked, enabled): (bool, bool)) {
    ops.push(Draw::Fill(frame, Ink::System(inside)));
    sunken(ops, frame);
    if checked {
        let ink = if enabled { Color::WindowText } else { Color::Shadow3d };
        for (from, to, row) in MARK {
            let top = frame.top.saturating_add(row);
            ops.push(Draw::Fill(Area { left: from, top, right: to, bottom: top.saturating_add(1) }, Ink::System(ink)));
        }
    }
}

/// ラジオボタンの丸の行: (行, 列の始め, 列の終わり, 色)。内の色は `None`。
const ROUND: [(i64, i64, i64, Option<Color>); 48] = [
    (0, 5, 9, Some(Color::Shadow3d)),
    (1, 3, 5, Some(Color::Shadow3d)),
    (1, 5, 9, Some(Color::DarkShadow3d)),
    (1, 9, 11, Some(Color::Shadow3d)),
    (2, 2, 3, Some(Color::Shadow3d)),
    (2, 3, 5, Some(Color::DarkShadow3d)),
    (2, 5, 9, None),
    (2, 9, 11, Some(Color::DarkShadow3d)),
    (2, 11, 12, Some(Color::Hilight3d)),
    (3, 2, 3, Some(Color::Shadow3d)),
    (3, 3, 4, Some(Color::DarkShadow3d)),
    (3, 4, 10, None),
    (3, 10, 11, Some(Color::Light3d)),
    (3, 11, 12, Some(Color::Hilight3d)),
    (4, 1, 2, Some(Color::Shadow3d)),
    (4, 2, 3, Some(Color::DarkShadow3d)),
    (4, 3, 11, None),
    (4, 11, 12, Some(Color::Light3d)),
    (4, 12, 13, Some(Color::Hilight3d)),
    (5, 1, 2, Some(Color::Shadow3d)),
    (5, 2, 3, Some(Color::DarkShadow3d)),
    (5, 3, 11, None),
    (5, 11, 12, Some(Color::Light3d)),
    (5, 12, 13, Some(Color::Hilight3d)),
    (6, 1, 2, Some(Color::Shadow3d)),
    (6, 2, 3, Some(Color::DarkShadow3d)),
    (6, 3, 11, None),
    (6, 11, 12, Some(Color::Light3d)),
    (6, 12, 13, Some(Color::Hilight3d)),
    (7, 1, 2, Some(Color::Shadow3d)),
    (7, 2, 3, Some(Color::DarkShadow3d)),
    (7, 3, 11, None),
    (7, 11, 12, Some(Color::Light3d)),
    (7, 12, 13, Some(Color::Hilight3d)),
    (8, 2, 3, Some(Color::Shadow3d)),
    (8, 3, 4, Some(Color::DarkShadow3d)),
    (8, 4, 10, None),
    (8, 10, 11, Some(Color::Light3d)),
    (8, 11, 12, Some(Color::Hilight3d)),
    (9, 2, 3, Some(Color::Shadow3d)),
    (9, 3, 5, Some(Color::Light3d)),
    (9, 5, 9, None),
    (9, 9, 11, Some(Color::Light3d)),
    (9, 11, 12, Some(Color::Hilight3d)),
    (10, 3, 5, Some(Color::Hilight3d)),
    (10, 5, 9, Some(Color::Light3d)),
    (10, 9, 11, Some(Color::Hilight3d)),
    (11, 5, 9, Some(Color::Hilight3d)),
];

/// 点の行: (行, 列の始め, 列の終わり)。
const SPOT: [(i64, i64, i64); 4] = [(4, 6, 8), (5, 5, 9), (6, 5, 9), (7, 6, 8)];

/// 左上 `at` の行 `row` の列 `from` から `to` の手前までの一行。
///
/// # 契約
/// - 後: 高さ 1 の矩形
const fn run(at: Point<i64>, (row, from, to): (i64, i64, i64)) -> Area {
    let top = at.y.saturating_add(row);
    Area { left: at.x.saturating_add(from), top, right: at.x.saturating_add(to), bottom: top.saturating_add(1) }
}

/// ラジオボタンの丸と点。
///
/// # 契約
/// - 後: `ops` の後ろに、丸の行と、`checked` なら点の行を足した (Windows 実機 guest/radio.golden)
fn dot<B>(ops: &mut Vec<Draw<B>>, at: Point<i64>, inside: Color, (checked, enabled): (bool, bool)) {
    for (row, from, to, color) in ROUND {
        ops.push(Draw::Fill(run(at, (row, from, to)), Ink::System(color.absent(Absent::Omitted, inside))));
    }
    if checked {
        let ink = if enabled { Color::WindowText } else { Color::Shadow3d };
        for spot in SPOT {
            ops.push(Draw::Fill(run(at, spot), Ink::System(ink)));
        }
    }
}
