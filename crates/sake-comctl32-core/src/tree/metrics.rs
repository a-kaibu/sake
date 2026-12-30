//! 木の寸法、項目の矩形、当たり、縦の送り。

use core::num::TryFromIntError;

use sake_geom::{Point, Rect};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::{ItemId, Tree};

/// 既定の字下げ。
const INDENT: i32 = 19;
/// 設定できる字下げの下限。
const LEAST_INDENT: i32 = 17;
/// 既定の項目の高さ。
const HEIGHT: i32 = 18;

/// 木の寸法と様式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Metrics {
    /// 一段の字下げ。
    pub indent: i32,
    /// 項目の高さ。
    pub height: i32,
    /// 根の項目にも線と開くボタンの場所があるか (TVS_LINESATROOT)。
    pub root_lines: bool,
    /// 開くボタンを持つか (TVS_HASBUTTONS)。
    pub buttons: bool,
}

impl Default for Metrics {
    fn default() -> Self {
        Self { indent: INDENT, height: HEIGHT, root_lines: false, buttons: false }
    }
}

impl Metrics {
    /// TVM_SETINDENT。
    ///
    /// # 契約
    /// - 後: 字下げは 17 より小さくならない @test(tests::metrics_follow_the_record)
    pub fn set_indent(&mut self, indent: i32) {
        self.indent = indent.max(LEAST_INDENT);
    }

    /// TVM_SETITEMHEIGHT。-1 は既定の高さ、奇数は一つ小さい偶数。前の高さを返す。
    ///
    /// # 契約
    /// - 拒む: -1 でない 2 より小さい高さは `None`
    /// - 後: 前の高さ @test(tests::metrics_follow_the_record)
    pub const fn set_height(&mut self, height: i32) -> Option<i32> {
        let next = match height {
            -1 => HEIGHT,
            2.. => height & !1,
            _ => return None,
        };
        Some(core::mem::replace(&mut self.height, next))
    }
}

/// 当たった所 (TVHT_*)。
pub mod hit {
    /// 名前の上。
    pub const LABEL: u32 = 0x0004;
    /// 字下げの上。
    pub const INDENT: u32 = 0x0008;
    /// 開くボタンの上。
    pub const BUTTON: u32 = 0x0010;
    /// 名前より右。
    pub const RIGHT: u32 = 0x0020;
    /// クライアントより上。
    pub const ABOVE: u32 = 0x0100;
    /// クライアントより下。
    pub const BELOW: u32 = 0x0200;
    /// クライアントより右。
    pub const TO_RIGHT: u32 = 0x0400;
    /// クライアントより左。
    pub const TO_LEFT: u32 = 0x0800;
}

/// クライアントの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Client {
    /// 幅 (縦のスクロールバーを除く)。
    pub width: i32,
    /// 高さ。
    pub height: i32,
}

/// 引きずりとみなす、押した点からの幅 (SM_CXDRAG と SM_CYDRAG)。
const DRAG_REACH: i32 = 4;

/// `down` で押したボタンが `at` まで動いたら引きずりか。
///
/// # 契約
/// - 後: 横か縦の差が幅を超えたら真 @test(tests::a_drag_leaves_the_square)
#[must_use]
pub const fn dragged(down: Point<i32>, at: Point<i32>) -> bool {
    down.x.abs_diff(at.x) > DRAG_REACH.unsigned_abs() || down.y.abs_diff(at.y) > DRAG_REACH.unsigned_abs()
}

/// WM_VSCROLL の送り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scroll {
    /// SB_LINEUP。
    LineUp,
    /// SB_LINEDOWN。
    LineDown,
    /// SB_PAGEUP。
    PageUp,
    /// SB_PAGEDOWN。
    PageDown,
    /// つまみの位置の行。
    To(u16),
    /// SB_TOP。
    First,
    /// SB_BOTTOM。
    Last,
    /// ホイールの行 (正は下へ)。
    Lines(i32),
}

/// ホイールの 1 目盛りの回し (WHEEL_DELTA) と、1 目盛りで送る行 (SPI_GETWHEELSCROLLLINES の既定)。
const NOTCH: i32 = 120;
const LINES: i32 = 3;

/// 行に変え残したホイールの回し。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Wheel(i32);

impl Wheel {
    /// `delta` の回しを足し、満ちた目盛りの分の送る行を取り出す (正は下へ)。
    ///
    /// # 契約
    /// - 後: 残りの大きさは 1 目盛り未満 @test(tests::wheel_turns_add_up_to_whole_notches)
    pub fn turn(&mut self, delta: i16) -> i32 {
        let total = self.0.saturating_add(i32::from(delta));
        let notches = total.checked_div(NOTCH).absent(Absent::DividedByZero, 0);
        self.0 = total.saturating_sub(notches.saturating_mul(NOTCH));
        notches.saturating_mul(LINES).saturating_neg()
    }
}

/// 当たりの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// TVHT_* のビット。
    pub flags: u32,
    /// 当たった項目。
    pub item: Option<ItemId>,
}

impl Tree {
    /// クライアントに丸ごと入る行の数。
    ///
    /// # 契約
    /// - 後: 高さを項目の高さで割った数 @test(tests::scrolling_keeps_the_row_in_view)
    #[must_use]
    pub fn page(&self, client: Client) -> usize {
        let rows = client.height.max(0).checked_div(self.metrics.height).absent(Absent::DividedByZero, 0);
        match usize::try_from(rows) {
            Ok(rows) => rows,
            Err(TryFromIntError { .. }) => 0,
        }
    }

    /// # 契約
    /// - 後: 一番上に見える項目 @test(tests::scrolling_keeps_the_row_in_view)
    #[must_use]
    pub fn first_visible(&self) -> Option<ItemId> {
        let rows = self.rows();
        rows.get(self.top.min(rows.len().saturating_sub(1))).copied()
    }

    /// 一番上の行を `row` にする。最後の行より先は下に空きを作らない。動いたら真。
    ///
    /// # 契約
    /// - 後: 一番上の行は 0 から「行の数 - 一度に見える数」まで @test(tests::scrolling_keeps_the_row_in_view)
    pub fn scroll_to(&mut self, row: usize, client: Client) -> bool {
        let next = row.min(self.rows().len().saturating_sub(self.page(client)));
        core::mem::replace(&mut self.top, next) != next
    }

    /// 一行送る (`down` なら下へ)。
    ///
    /// # 契約
    /// - 後: [`Tree::scroll_to`] の範囲で一行 @test(tests::scrolling_keeps_the_row_in_view)
    pub fn line(&mut self, down: bool, client: Client) {
        let row = if down { self.top.saturating_add(1) } else { self.top.saturating_sub(1) };
        self.scroll_to(row, client);
    }

    /// WM_VSCROLL で送る。ページは一度に見える数より一行少ない。動いたら真。
    ///
    /// # 契約
    /// - 後: 一番上の行は [`Tree::scroll_to`] の範囲 @test(tests::scroll_requests_stay_in_range)
    pub fn scroll(&mut self, request: Scroll, client: Client) -> bool {
        let page = self.page(client).saturating_sub(1).max(1);
        let row = match request {
            Scroll::Lines(lines) => {
                let by = match usize::try_from(lines.unsigned_abs()) {
                    Ok(by) => by,
                    Err(TryFromIntError { .. }) => usize::MAX,
                };
                if lines < 0 { self.top.saturating_sub(by) } else { self.top.saturating_add(by) }
            }
            Scroll::LineUp => self.top.saturating_sub(1),
            Scroll::LineDown => self.top.saturating_add(1),
            Scroll::PageUp => self.top.saturating_sub(page),
            Scroll::PageDown => self.top.saturating_add(page),
            Scroll::To(row) => usize::from(row),
            Scroll::First => 0,
            Scroll::Last => usize::MAX,
        };
        self.scroll_to(row, client)
    }

    /// 項目が見える所まで送る。動いたら真。
    ///
    /// # 契約
    /// - 後: 見える行にある項目は、上か下の端に入るだけ送る @test(tests::scrolling_keeps_the_row_in_view)
    pub fn reveal(&mut self, item: ItemId, client: Client) -> bool {
        let Some(row) = self.rows().iter().position(|other| *other == item) else {
            return false;
        };
        let page = self.page(client).max(1);
        if row < self.top {
            self.scroll_to(row, client)
        } else if row >= self.top.saturating_add(page) {
            self.scroll_to(row.saturating_add(1).saturating_sub(page), client)
        } else {
            self.scroll_to(self.top, client)
        }
    }

    /// 名前の左端。
    ///
    /// # 契約
    /// - 後: 字下げ × (深さ + 根の線があれば 1) @test(tests::rectangles_and_hits_follow_the_record)
    #[must_use]
    pub fn text_left(&self, item: ItemId) -> i32 {
        let level = match i32::try_from(self.level(item)) {
            Ok(level) => level,
            Err(TryFromIntError { .. }) => i32::MAX,
        };
        self.metrics.indent.saturating_mul(level.saturating_add(i32::from(self.metrics.root_lines)))
    }

    /// 項目の行の上下の端 (見える行にない項目は `None`)。
    fn row_top(&self, item: ItemId) -> Option<i32> {
        let row = self.rows().iter().position(|other| *other == item)?;
        let offset = i64::try_from(row).ok()?.saturating_sub(i64::try_from(self.top).ok()?);
        Some(i32::try_from(offset).ok()?.saturating_mul(self.metrics.height))
    }

    /// 項目の行の全体の矩形 (幅はクライアントの幅)。
    ///
    /// # 契約
    /// - 拒む: 畳んだ中の項目は `None`
    /// - 後: 行の矩形 @test(tests::rectangles_and_hits_follow_the_record)
    #[must_use]
    pub fn row_rect(&self, item: ItemId, client: Client) -> Option<Rect<i32>> {
        let top = self.row_top(item)?;
        Some(Rect { left: 0, top, right: client.width, bottom: top.saturating_add(self.metrics.height) })
    }

    /// 項目の名前の矩形。`width` は名前の欄の幅。
    ///
    /// # 契約
    /// - 拒む: 畳んだ中の項目は `None`
    /// - 後: 名前の矩形 @test(tests::rectangles_and_hits_follow_the_record)
    #[must_use]
    pub fn text_rect(&self, item: ItemId, width: i32) -> Option<Rect<i32>> {
        let top = self.row_top(item)?;
        let left = self.text_left(item);
        Some(Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(self.metrics.height) })
    }

    /// 点の当たり。`width` は項目の名前の欄の幅を答える。
    ///
    /// # 契約
    /// - 拒む: 最後の行より下の点 (Windows で測っていない) は `None`
    /// - 後: TVHT_* と項目 @test(tests::rectangles_and_hits_follow_the_record)
    pub fn hit(&self, at: Point<i32>, client: Client, width: impl FnOnce(ItemId) -> i32) -> Option<Hit> {
        let outside = [(at.y < 0, hit::ABOVE), (at.y > client.height, hit::BELOW), (at.x < 0, hit::TO_LEFT), (at.x >= client.width, hit::TO_RIGHT)];
        for (is, flags) in outside {
            if is {
                return Some(Hit { flags, item: None });
            }
        }
        let below = usize::try_from(at.y.checked_div(self.metrics.height)?).ok()?;
        let item = self.rows().get(self.top.saturating_add(below)).copied()?;
        let left = self.text_left(item);
        let flags = if at.x < left {
            let button = self.metrics.buttons && at.x >= left.saturating_sub(self.metrics.indent) && self.node(item).is_some_and(|node| !node.children().is_empty());
            if button { hit::BUTTON } else { hit::INDENT }
        } else if at.x < left.saturating_add(width(item)) {
            hit::LABEL
        } else {
            hit::RIGHT
        };
        Some(Hit { flags, item: Some(item) })
    }
}
