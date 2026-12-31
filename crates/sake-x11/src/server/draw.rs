//! 文字の描画と、消すこと。画面は画素でなく、見えている文字の並びとして持つ。

use sake_geom::{Point, Rect};
use sake_num::Clamped as _;
use sake_ordered::BTreeMap as Map;

use super::id::{ContextId, PixmapId, WindowId};
use super::resource::Context;
use super::crossing::Mode;
use super::window::mask;
use super::{Code, Fail, Server};
use crate::font;
use crate::region::Region;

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
    let width = i32::from(font::ADVANCE).saturating_mul(i32::clamped(text.len()));
    Rect { left: at.x, top: at.y.saturating_sub(i32::from(font::ASCENT)), right: at.x.saturating_add(width), bottom: at.y.saturating_add(i32::from(font::DESCENT)) }
}

/// `drawn` に全部を覆われない文字だけを残す。
fn keep_uncovered(written: &mut Vec<Written>, drawn: &Region) {
    written.retain(|written| !Region::new(written.area).subtract(drawn).is_empty());
}

/// `context` の切り抜きの中の `area`。
pub(super) fn clipped(context: &Context, area: Rect<i32>) -> Region {
    let area = Region::new(area);
    match &context.clip {
        Some(clip) => area.intersection(&clip.moved(context.clip_origin)),
        None => area,
    }
}

/// 描く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drawable {
    Window(WindowId),
    Pixmap,
}

/// 一度に送る `Expose` の長方形の数の上限 (Xorg の `RECTLIMIT`)。
const EXPOSED_LIMIT: usize = 25;

impl Server {
    /// 描ける drawable なら、その形と深さ。
    pub(super) fn paintable(&self, drawable: u32) -> Result<(Drawable, u8), Fail> {
        if let Some(window) = self.windows.get(WindowId(drawable)) {
            return if window.input_only { Err(Fail::Error(Code::Match, drawable)) } else { Ok((Drawable::Window(WindowId(drawable)), window.depth)) };
        }
        let pixmap = self.resources.pixmap(PixmapId(drawable)).ok_or(Fail::Error(Code::Drawable, drawable))?;
        Ok((Drawable::Pixmap, pixmap.depth))
    }

    /// 描く先と GC を確かめる。
    pub(super) fn drawing(&self, drawable: u32, context: ContextId) -> Result<(Drawable, Context), Fail> {
        let (target, depth) = self.paintable(drawable)?;
        let found = self.resources.context(context).ok_or(Fail::Error(Code::GContext, context.0))?;
        if found.depth != depth {
            return Err(Fail::Error(Code::Match, drawable));
        }
        Ok((target, found.clone()))
    }

    /// ウィンドウの中の点の集まりを画面の座標にして、見えている所との重なりを返す。
    pub(super) fn seen(&self, window: WindowId, drawn: &Region) -> Region {
        self.windows.visible(window).intersection(&drawn.moved(self.windows.origin(window)))
    }

    /// `drawn` に全部を覆われる文字を捨てる。
    pub(super) fn cover(&mut self, window: WindowId, drawn: &Region) {
        if self.seen(window, drawn).is_empty() {
            return;
        }
        if let Some(window) = self.windows.get_mut(window) {
            keep_uncovered(&mut window.written, drawn);
        }
    }

    /// `context` の切り抜きで文字を書く。見えない所にだけ書いた文字は残らない。
    pub(super) fn write(&mut self, window: WindowId, context: &Context, at: Point<i32>, text: &[u8]) {
        let area = area(at, text);
        let drawn = clipped(context, area);
        if text.is_empty() || self.seen(window, &drawn).is_empty() {
            return;
        }
        if let Some(window) = self.windows.get_mut(window) {
            keep_uncovered(&mut window.written, &drawn);
            window.written.push(Written { area, text: text.to_vec() });
        }
    }

    /// 見えるようになった所 `exposed` (画面の座標) の中身は失われている。重なる文字を捨て、`Expose` を送る。
    pub(super) fn expose(&mut self, window: WindowId, exposed: &Region) {
        if exposed.is_empty() {
            return;
        }
        let mut local = self.local(window, exposed);
        // Xorg は長方形が多いと全体を囲む一つにして、その中で見えている所を塗り直す。
        let mut erased = local.clone();
        if local.len() > EXPOSED_LIMIT && self.windows.get(window).is_some_and(|window| window.selects(mask::EXPOSURE)) {
            let extent = local.iter().copied().reduce(|all, rect| Rect {
                left: all.left.min(rect.left),
                top: all.top.min(rect.top),
                right: all.right.max(rect.right),
                bottom: all.bottom.max(rect.bottom),
            });
            local = extent.into_iter().collect();
            let visible = self.windows.visible(window);
            let visible = self.local(window, &visible);
            erased = Region::covering(&local).intersection(&Region::covering(&visible)).rects().to_vec();
        }
        if let Some(window) = self.windows.get_mut(window) {
            window.written.retain(|written| !erased.iter().any(|rect| !Region::new(*rect).intersection(&Region::new(written.area)).is_empty()));
        }
        self.expose_events(window, &local);
    }

    /// 画面の座標の `region` の長方形を、ウィンドウの中の座標にする。
    pub(super) fn local(&self, window: WindowId, region: &Region) -> Vec<Rect<i32>> {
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
    pub(super) fn expose_events(&mut self, window: WindowId, rects: &[Rect<i32>]) {
        let Some(listeners) = self.windows.get(window).map(|window| window.listeners(mask::EXPOSURE)) else { return };
        for client in listeners {
            for (index, rect) in rects.iter().enumerate() {
                let more = u16::clamped(rects.len().saturating_sub(index).saturating_sub(1));
                self.event(client, 12, 0, |out| {
                    out.u32(window.0)
                        .i16(rect.left)
                        .i16(rect.top)
                        .i16(rect.right.saturating_sub(rect.left))
                        .i16(rect.bottom.saturating_sub(rect.top))
                        .u16(more)
                });
            }
        }
    }

    /// 覆われ方が変わっていれば、選んでいる接続に `VisibilityNotify` を送る。
    fn notice_visibility(&mut self, id: WindowId) {
        let now = self.windows.visibility(id);
        let Some(window) = self.windows.get_mut(id) else { return };
        if core::mem::replace(&mut window.visibility, now) == now {
            return;
        }
        let Some(now) = now else { return };
        for client in self.listeners(id, mask::VISIBILITY) {
            self.event(client, 15, 0, |out| out.u32(id.0).u8(now.number()));
        }
    }

    /// `change` の前後で見えるようになった所に `Expose` を送る。
    pub(super) fn repaint(&mut self, change: impl FnOnce(&mut Server)) {
        self.repaint_preserving(|server| {
            change(server);
            Map::new()
        });
    }

    /// [`Server::repaint`] で、`change` が中身の残る所 (画面の座標) を返すウィンドウは、その他を見えるようになった所にする。
    /// 返さないウィンドウの中身は、ウィンドウと一緒に動く。
    pub(super) fn repaint_preserving(&mut self, change: impl FnOnce(&mut Server) -> Map<WindowId, Region>) {
        let before: Vec<(WindowId, Region)> = self
            .windows
            .subtree(super::ROOT)
            .into_iter()
            .map(|id| {
                let origin = self.windows.origin(id);
                // ウィンドウの中の座標で覚える。
                (id, self.windows.visible(id).moved(Point { x: origin.x.saturating_neg(), y: origin.y.saturating_neg() }))
            })
            .collect();
        let preserved = change(self);
        self.release_unviewable();
        self.revert_focus();
        // Xorg は、覆われ方を全て知らせてから `Expose` を送る。
        for id in self.windows.subtree(super::ROOT) {
            self.notice_visibility(id);
        }
        for id in self.windows.subtree(super::ROOT) {
            let now = self.windows.visible(id);
            let exposed = if let Some(kept) = preserved.get(&id) {
                now.subtract(kept)
            } else {
                match before.iter().find(|(known, _)| *known == id) {
                    Some((_, before)) => now.subtract(&before.moved(self.windows.origin(id))),
                    None => now,
                }
            };
            self.expose(id, &exposed);
        }
        self.retarget(Mode::Normal);
    }
}
