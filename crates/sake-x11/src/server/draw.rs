//! 文字の描画と、消すこと。画面は画素でなく、見えている文字の並びとして持つ。

use sake_geom::{Point, Rect};
use sake_num::Clamped as _;

use super::window::mask;
use super::{Code, Fail, Server};
use crate::region::Region;

/// `fixed` (6x13) の一字の幅。
const ADVANCE: i32 = 6;
/// 基準の線より上の高さ。
const ASCENT: i32 = 11;
/// 基準の線より下の高さ。
const DESCENT: i32 = 2;

/// 描いて残っている文字。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Written {
    /// ウィンドウの中の、字の囲み。
    pub(super) area: Rect<i32>,
    /// 一字一バイト (ISO 8859-1)。
    pub(super) text: Vec<u8>,
}

/// 基準の点 `at` から `text` を書いたときの囲み。
pub(super) fn area(at: Point<i32>, text: &[u8]) -> Rect<i32> {
    let width = ADVANCE.saturating_mul(i32::clamped(text.len()));
    Rect { left: at.x, top: at.y.saturating_sub(ASCENT), right: at.x.saturating_add(width), bottom: at.y.saturating_add(DESCENT) }
}

/// `area` に全部を覆われない文字だけを残す。
fn keep_uncovered(written: &mut Vec<Written>, area: Rect<i32>) {
    let area = Region::new(area);
    written.retain(|written| !Region::new(written.area).subtract(&area).is_empty());
}

impl Server {
    /// 描けるウィンドウであることを確かめる。
    pub(super) fn paintable(&self, drawable: u32) -> Result<(), Fail> {
        let window = self.windows.get(drawable).ok_or(Fail::Error(Code::Drawable, drawable))?;
        if window.input_only { Err(Fail::Error(Code::Match, drawable)) } else { Ok(()) }
    }

    /// 描く先のウィンドウと GC を確かめる。
    pub(super) fn drawable(&self, drawable: u32, context: u32) -> Result<super::Context, Fail> {
        self.paintable(drawable)?;
        self.contexts.get(&context).copied().ok_or(Fail::Error(Code::GContext, context))
    }

    /// ウィンドウの中の長方形を画面の座標にして、見えている所との重なりを返す。
    pub(super) fn seen(&self, window: u32, area: Rect<i32>) -> Region {
        let origin = self.windows.origin(window);
        let placed = Rect {
            left: area.left.saturating_add(origin.x),
            top: area.top.saturating_add(origin.y),
            right: area.right.saturating_add(origin.x),
            bottom: area.bottom.saturating_add(origin.y),
        };
        self.windows.visible(window).intersection(&Region::new(placed))
    }

    /// `area` に全部を覆われる文字を捨てる。
    pub(super) fn cover(&mut self, window: u32, area: Rect<i32>) {
        if self.seen(window, area).is_empty() {
            return;
        }
        if let Some(window) = self.windows.get_mut(window) {
            keep_uncovered(&mut window.written, area);
        }
    }

    /// 文字を書く。見えない所にだけ書いた文字は残らない。
    pub(super) fn write(&mut self, window: u32, at: Point<i32>, text: &[u8]) {
        let area = area(at, text);
        if text.is_empty() || self.seen(window, area).is_empty() {
            return;
        }
        if let Some(window) = self.windows.get_mut(window) {
            keep_uncovered(&mut window.written, area);
            window.written.push(Written { area, text: text.to_vec() });
        }
    }

    /// 見えるようになった所 `exposed` (画面の座標) の中身は失われている。重なる文字を捨て、`Expose` を送る。
    pub(super) fn expose(&mut self, window: u32, exposed: &Region) {
        if exposed.is_empty() {
            return;
        }
        let local = self.local(window, exposed);
        if let Some(window) = self.windows.get_mut(window) {
            window.written.retain(|written| !local.iter().any(|rect| !Region::new(*rect).intersection(&Region::new(written.area)).is_empty()));
        }
        self.expose_events(window, &local);
    }

    /// 画面の座標の `region` の長方形を、ウィンドウの中の座標にする。
    pub(super) fn local(&self, window: u32, region: &Region) -> Vec<Rect<i32>> {
        let origin = self.windows.origin(window);
        region
            .rects()
            .iter()
            .map(|rect| Rect {
                left: rect.left.saturating_sub(origin.x),
                top: rect.top.saturating_sub(origin.y),
                right: rect.right.saturating_sub(origin.x),
                bottom: rect.bottom.saturating_sub(origin.y),
            })
            .collect()
    }

    /// `Expose` を、選んでいる接続に長方形ごとに送る。`rects` はウィンドウの中の座標。
    pub(super) fn expose_events(&mut self, window: u32, rects: &[Rect<i32>]) {
        let Some(listeners) = self.windows.get(window).map(|window| window.listeners(mask::EXPOSURE)) else { return };
        for client in listeners {
            for (index, rect) in rects.iter().enumerate() {
                let more = u16::clamped(rects.len().saturating_sub(index).saturating_sub(1));
                self.event(client, 12, 0, |out| {
                    out.u32(window)
                        .i16(rect.left)
                        .i16(rect.top)
                        .i16(rect.right.saturating_sub(rect.left))
                        .i16(rect.bottom.saturating_sub(rect.top))
                        .u16(more)
                });
            }
        }
    }

    /// `change` の前後で見えるようになった所に `Expose` を送る。
    pub(super) fn repaint(&mut self, change: impl FnOnce(&mut Server)) {
        let before: Vec<(u32, Region)> = self.windows.subtree(super::ROOT).into_iter().map(|id| (id, self.windows.visible(id))).collect();
        change(self);
        for id in self.windows.subtree(super::ROOT) {
            let now = self.windows.visible(id);
            let exposed = match before.iter().find(|(known, _)| *known == id) {
                Some((_, before)) => now.subtract(before),
                None => now,
            };
            self.expose(id, &exposed);
        }
    }
}
