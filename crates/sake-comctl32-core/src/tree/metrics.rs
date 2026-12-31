//! 木の寸法、項目の矩形、当たり、縦の送り。

use core::num::TryFromIntError;

use sake_geom::{Point, Rect};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::images::Images;

use super::scroll::Scroll;
use super::{ItemId, Tree};

/// 既定の字下げ。
const INDENT: i32 = 19;
/// 設定できる字下げの下限。
const LEAST_INDENT: i32 = 17;
/// 既定の項目の高さ。
pub(super) const HEIGHT: i32 = 18;

/// 木の寸法と様式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Metrics {
    /// 一段の字下げ。
    pub indent: i32,
    /// 項目の高さ。
    pub height: i32,
    /// 書体の tmHeight。
    pub(super) tall: i32,
    /// 書体だけで決まる項目の高さ。
    pub(super) natural: i32,
    /// TVM_SETITEMHEIGHT で高さを決めたか。決めた高さは書体と画像の一覧を替えても残る。
    pub(super) fixed: bool,
    /// 根の項目にも線と開くボタンの場所があるか (TVS_LINESATROOT)。
    pub root_lines: bool,
    /// 開くボタンを持つか (TVS_HASBUTTONS)。
    pub buttons: bool,
    /// 項目の画像の一覧。
    pub images: Option<Images>,
    /// 奇数の高さをそのまま持つか (TVS_NONEVENHEIGHT)。
    pub odd_heights: bool,
}

impl Default for Metrics {
    fn default() -> Self {
        Self { indent: INDENT, height: HEIGHT, tall: HEIGHT - 2, natural: HEIGHT, fixed: false, root_lines: false, buttons: false, images: None, odd_heights: false }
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

    /// TVM_SETITEMHEIGHT。-1 は既定の高さ、奇数は TVS_NONEVENHEIGHT でなければ一つ小さい偶数。前の高さを返す。
    ///
    /// # 契約
    /// - 拒む: -1 でない 2 より小さい高さは `None`
    /// - 後: 前の高さ @test(tests::metrics_follow_the_record)
    pub const fn set_height(&mut self, height: i32) -> Option<i32> {
        let (next, fixed) = match height {
            -1 => (self.fit(), false),
            2.. if self.odd_heights => (height, true),
            2.. => (height & !1, true),
            _ => return None,
        };
        self.fixed = fixed;
        Some(core::mem::replace(&mut self.height, next))
    }

    /// 決めていない高さ: 書体の高さと画像の高さの大きい方。
    pub(super) const fn fit(&self) -> i32 {
        match self.images {
            // 奇数の画像の高さは偶数に切り上げる (guest/treefont.golden の 17 画素)。
            Some(found) if found.height.saturating_add(found.height & 1) > self.natural => found.height.saturating_add(found.height & 1),
            Some(_) | None => self.natural,
        }
    }

    /// 書体を替えた。`tall` は書体の tmHeight。項目の高さは 3 を足して偶数に切り下げた値と画像の高さの大きい方で、
    /// TVM_SETITEMHEIGHT で決めた高さは残る (guest/treefont.golden)。
    ///
    /// # 契約
    /// - 後: 高さは上の値 @test(tests::metrics_follow_the_font)
    pub const fn set_font(&mut self, tall: i32) {
        self.tall = tall;
        let natural = tall.saturating_add(3);
        self.natural = if self.odd_heights { natural } else { natural & !1 };
        if !self.fixed {
            self.height = self.fit();
        }
    }
}

/// 当たった所 (TVHT_*)。
pub mod hit {
    /// 画像の上。
    pub const ICON: u32 = 0x0002;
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
/// - 後: `at` が `down` を幅だけ四方へ広げた矩形 (右と下の辺は含まない) の外なら真 (guest/treemouse.golden の reach) @test(tests::a_drag_leaves_the_square)
#[must_use]
pub const fn dragged(down: Point<i32>, at: Point<i32>) -> bool {
    !within(down.x, at.x) || !within(down.y, at.y)
}

/// `at` が `down` の前後の幅の中 (後ろの端は含まない) か。
const fn within(down: i32, at: i32) -> bool {
    at >= down.saturating_sub(DRAG_REACH) && at < down.saturating_add(DRAG_REACH)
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

    /// 開いた項目の下の行が見える所まで送る。動いたら真。
    ///
    /// # 契約
    /// - 後: 下の最後の行が見えていれば送らない。外なら、項目の行と、最後の行が下の端に入る行の小さい方を上にする。畳んだ中の項目は末尾へ送る
    ///   (guest/treemouse.golden の reveals) @test(tests::an_opened_item_shows_what_it_holds)
    pub fn reveal_children(&mut self, item: ItemId, client: Client) -> bool {
        let rows = self.rows();
        let page = self.page(client).max(1);
        let Some(row) = rows.iter().position(|other| *other == item) else {
            return self.scroll_to(rows.len().saturating_sub(page), client);
        };
        let level = self.level(item);
        let mut last = row;
        for (at, below) in rows.iter().enumerate().skip(row.saturating_add(1)) {
            if self.level(*below) <= level {
                break;
            }
            last = at;
        }
        if last >= self.top && last < self.top.saturating_add(page) {
            return false;
        }
        self.scroll_to(row.min(last.saturating_add(1).saturating_sub(page)), client)
    }

    /// 名前の左端。
    ///
    /// # 契約
    /// - 後: 字下げ × (深さ + 根の線があれば 1) に画像の幅を足す @test(tests::rectangles_and_hits_follow_the_record)
    #[must_use]
    pub fn text_left(&self, item: ItemId) -> i32 {
        let level = match i32::try_from(self.level(item)) {
            Ok(level) => level,
            Err(TryFromIntError { .. }) => i32::MAX,
        };
        self.metrics.indent.saturating_mul(level.saturating_add(i32::from(self.metrics.root_lines))).saturating_add(self.metrics.image_slot())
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
        let outside = [(at.y < 0, hit::ABOVE), (at.y > client.height, hit::BELOW), (at.x < 0, hit::TO_LEFT), (at.x > client.width, hit::TO_RIGHT)];
        for (is, flags) in outside {
            if is {
                return Some(Hit { flags, item: None });
            }
        }
        let below = usize::try_from(at.y.checked_div(self.metrics.height)?).ok()?;
        let item = self.rows().get(self.top.saturating_add(below)).copied()?;
        let left = self.text_left(item);
        let picture = left.saturating_sub(self.metrics.image_slot());
        let flags = if at.x < picture {
            let button = self.metrics.buttons && at.x >= picture.saturating_sub(self.metrics.indent) && self.node(item).is_some_and(|node| !node.children().is_empty());
            if button { hit::BUTTON } else { hit::INDENT }
        } else if at.x < left {
            hit::ICON
        } else if at.x <= left.saturating_add(width(item)) {
            hit::LABEL
        } else {
            hit::RIGHT
        };
        Some(Hit { flags, item: Some(item) })
    }
}
