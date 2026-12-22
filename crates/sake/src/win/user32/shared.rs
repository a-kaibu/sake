//! 子のウィンドウの面: 子は自分の面を持たず、いちばん上の親の面の中の、自分のクライアントの長方形へ描く (Windows の画面と同じく、
//! 親に描いた所へ子が重なり、子が描かなければ親の絵が残る。guest/ctlpaint.golden の画素)。
//!
//! gdi32 は面を「ウィンドウのクライアントの左上から並んだ画素」として読み書きする。子にはその並びの写しを [`Shared::lift`] で
//! 作り、書いた後で [`Shared::lower`] で親の面へ戻す。親のクライアントからはみ出した所は写しでは 0 で、書いても残らない。

use super::family::Family;
use super::{Hwnd, Rect, User};
use crate::guest::host_len;
use crate::win::gdi32::surface::{Area, Region};

/// 32 ビットの画素のバイト数。
const PIXEL: usize = 4;

/// いちばん上の親の面の中の、子のクライアントの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shared {
    /// いちばん上の親。
    pub(super) root: Hwnd,
    /// 親のクライアントの左上から子のクライアントの左上まで (横、縦)。
    offset: (i64, i64),
    /// 子のクライアントの大きさ (幅、高さ)。
    size: (u32, u32),
    /// 親のクライアントの大きさ (幅、高さ)。
    root_size: (u32, u32),
}

/// 子の写しと親の面の、同じ画素の並ぶ行の一切れ (画素の番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Run {
    /// 子の写しの中の始まり。
    pub(super) child: i64,
    /// 親の面の中の始まり。
    pub(super) root: i64,
    /// 画素の数。
    pub(super) len: i64,
}

/// 大きさ `size` の子を親の面 (`root_size`) の `offset` に置いたときの、子の行 `y` のうち親の面の中にある一切れ。
///
/// # 契約
/// - 拒む: 行が子か親の外か、親の面の中に画素が無ければ `None`
/// - 後: 子の (x, y) が親の (offset.0 + x, offset.1 + y) に当たる、両方の中の全ての x の並び @test(a_child_row_maps_pixel_by_pixel) @kani(user_shared_run)
///
/// 篩型で絞らない: 大きさと位置はどの値でも (外は拒む)
#[must_use]
#[flux_rs::spec(fn((i64, i64), (i64, i64), (i64, i64), i64) -> Option<Run>)]
pub(super) const fn run((width, height): (i64, i64), (across, down): (i64, i64), (root_width, root_height): (i64, i64), y: i64) -> Option<Run> {
    let row = down.saturating_add(y);
    if y < 0 || y >= height || row < 0 || row >= root_height {
        return None;
    }
    let left = if across < 0 { across.saturating_neg() } else { 0 };
    let room = root_width.saturating_sub(across);
    let right = if room < width { room } else { width };
    if left >= right {
        return None;
    }
    let child = y.saturating_mul(width).saturating_add(left);
    let root = row.saturating_mul(root_width).saturating_add(across.saturating_add(left));
    Some(Run { child, root, len: right.saturating_sub(left) })
}

/// 画素の番号 `start` から `len` 画素のバイトの範囲。
///
/// # 契約
/// - 拒む: 負の番号か、あふれれば `None`
/// - 後: 4 バイトごとの画素の範囲 @test(a_child_row_maps_pixel_by_pixel)
///
/// 篩型で絞らない: 番号はどの値でも (収まらなければ拒む)
#[flux_rs::spec(fn(i64, i64) -> Option<core::ops::Range<usize>>)]
fn bytes_of(start: i64, len: i64) -> Option<core::ops::Range<usize>> {
    let start = usize::try_from(start).ok()?.checked_mul(PIXEL)?;
    let len = usize::try_from(len).ok()?.checked_mul(PIXEL)?;
    Some(start..start.checked_add(len)?)
}

impl Shared {
    /// 親を持たないウィンドウ `root` (クライアントの大きさ `size`) の、自分の面の全体。
    ///
    /// # 契約
    /// - 後: 面と同じ大きさで、ずれの無い場所 @test(a_child_draws_on_the_surface_the_host_sees)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (面の長さは u64 で計算する)
    #[flux_rs::spec(fn(Hwnd, (u32, u32)) -> Shared)]
    pub(super) const fn whole(root: Hwnd, size: (u32, u32)) -> Shared {
        Shared { root, offset: (0, 0), size, root_size: size }
    }

    /// 面のバイト数 (幅 × 高さ × 4)。
    ///
    /// # 契約
    /// - 後: 大きさ `size` の面のバイト数 @test(a_child_row_maps_pixel_by_pixel)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (飽和で計算する)
    #[flux_rs::spec(fn((u32, u32)) -> usize)]
    pub(super) fn len((width, height): (u32, u32)) -> usize {
        host_len(width).saturating_mul(host_len(height)).saturating_mul(PIXEL)
    }

    /// 子の行 `y` のうち親の面の中にある一切れ ([`run`])。
    ///
    /// # 契約
    /// - 拒む: 親の面の中に画素が無ければ `None`
    /// - 後: 両方の中の全ての画素の並び @test(a_child_row_maps_pixel_by_pixel)
    ///
    /// 篩型で絞らない: 行はどの値でも (外は拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<Run>)]
    fn row(&self, y: u32) -> Option<Run> {
        let wide = |(width, height): (u32, u32)| (i64::from(width), i64::from(height));
        run(wide(self.size), self.offset, wide(self.root_size), i64::from(y))
    }

    /// 子のクライアントの大きさ。
    ///
    /// # 契約
    /// - 後: 作ったときの子の大きさ
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[flux_rs::spec(fn(&Self) -> (u32, u32))]
    pub(super) const fn size(&self) -> (u32, u32) {
        self.size
    }

    /// 親の面 `surface` から作る、子のクライアントの画素 (上から下への 32 ビットの行) のバイトの範囲 `range` の写し。
    ///
    /// # 契約
    /// - 後: 子の (x, y) の画素は親の面の対応する画素、親の面の外と、まだ描いていない親の面は 0。範囲の外の行は見ない @test(a_child_row_maps_pixel_by_pixel)
    ///
    /// 篩型で絞らない: 面と範囲はどの長さでも (外は 0)
    #[must_use]
    #[flux_rs::spec(fn(&Self, &[u8], core::ops::Range<usize>) -> Vec<u8>)]
    pub(super) fn lift(&self, surface: &[u8], range: core::ops::Range<usize>) -> Vec<u8> {
        let mut pixels = vec![0; range.len()];
        let stride = host_len(self.size.0).saturating_mul(PIXEL);
        let row_of = |at: usize| at.checked_div(stride).and_then(|row| u32::try_from(row).ok()).unwrap_or(u32::MAX);
        let bottom = row_of(range.end.saturating_sub(1)).saturating_add(1).min(self.size.1);
        for y in row_of(range.start)..bottom {
            let Some(run) = self.row(y) else { continue };
            let (Some(to), Some(from)) = (bytes_of(run.child, run.len), bytes_of(run.root, run.len)) else { continue };
            // 行のうち、範囲に入る所。
            let (start, end) = (to.start.max(range.start), to.end.min(range.end));
            let from = from.start.saturating_add(start.saturating_sub(to.start))..from.start.saturating_add(end.saturating_sub(to.start));
            if let (Some(to), Some(from)) = (pixels.get_mut(start.saturating_sub(range.start)..end.saturating_sub(range.start)), surface.get(from)) {
                to.copy_from_slice(from);
            }
        }
        pixels
    }

    /// 子の写し `pixels` を親の面 `surface` へ戻す (面は親のクライアントの大きさにする)。
    ///
    /// # 契約
    /// - 後: 親の面の、子のクライアントの中の画素は写しの対応する画素、他は前のまま (足した所は 0) @test(a_child_row_maps_pixel_by_pixel)
    /// - 変える: surface
    #[flux_rs::spec(fn(&Self, &mut Vec<u8>, &[u8]))]
    pub(super) fn lower(&self, surface: &mut Vec<u8>, pixels: &[u8]) {
        let width = i64::from(self.size.0);
        self.rows(surface, |y, left, to| {
            let start = i64::try_from(y).ok().and_then(|y| y.checked_mul(width)).zip(i64::try_from(left).ok()).and_then(|(row, left)| row.checked_add(left));
            let from = start.and_then(|start| bytes_of(start, 0)).and_then(|from| pixels.get(from.start..)).and_then(|from| from.get(..to.len()));
            if let Some(from) = from {
                to.copy_from_slice(from);
            }
        });
    }

    /// 親の面 `surface` を親のクライアントの大きさにして、その中の子の画素を、子の行ごとに `draw` に直に書かせる (子の写しを作らない)。
    ///
    /// # 契約
    /// - 後: 親の面の中に画素のある子の行ごとに、上から順に、子の中の行・初めの列と、親の面のその画素の並びで `draw` を呼ぶ。子の外は前のまま (足した所は 0) @test(a_child_row_maps_pixel_by_pixel)
    /// - 変える: surface
    ///
    /// 篩型で絞らない: `draw` に渡す行と列は子の大きさの中の値で、面の外は渡さない
    #[flux_rs::spec(fn<F>(&Self, &mut Vec<u8>, F))]
    pub(super) fn rows<F: FnMut(usize, usize, &mut [u8])>(&self, surface: &mut Vec<u8>, mut draw: F) {
        surface.resize(Self::len(self.root_size), 0);
        for y in 0..self.size.1 {
            let Some(run) = self.row(y) else { continue };
            let left = run.child.saturating_sub(i64::from(y).saturating_mul(i64::from(self.size.0)));
            let (Ok(left), Some(to)) = (usize::try_from(left), bytes_of(run.root, run.len).and_then(|to| surface.get_mut(to))) else { continue };
            draw(host_len(y), left, to);
        }
    }
}

impl User {
    /// ウィンドウ `hwnd` の長方形とクライアントを替え、子孫を同じだけクライアントの左上と共に動かす (子の長方形も画面の座標で持つ)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無いか、動かした座標が 32 ビットを超えれば `None` で何も変えない
    /// - 後: 長方形が `window`・`client` で、子孫はクライアントの左上の動いた分だけ動き、様式で隠したウィンドウの前に得た DC の描ける範囲は空になる @test(placing_a_window_carries_its_children)
    /// - 変える: self.windows, self.style_hidden
    pub(super) fn place(&mut self, hwnd: Hwnd, window: Rect, client: Rect) -> Option<()> {
        let old = self.windows.get(&hwnd)?.client;
        let (across, down) = (client.left.checked_sub(old.left)?, client.top.checked_sub(old.top)?);
        let mut places = vec![(hwnd, window, client)];
        for child in super::family::descendants(self, hwnd) {
            let entry = self.windows.get(&child)?;
            places.push((child, entry.window.moved(across, down)?, entry.client.moved(across, down)?));
        }
        for (target, window, client) in places {
            if let Some(entry) = self.windows.get_mut(&target) {
                entry.window = window;
                entry.client = client;
                self.style_hidden.settle(target);
            }
        }
        Some(())
    }

    /// ウィンドウ `hwnd` のクライアントの全体と、見える子孫の見える所を更新の領域にして消去を求める。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None` で何も変えない
    /// - 後: ウィンドウと見える子孫の全てが描き直しを待つ @test(sake::guests bootdlg::the_default_host_matches_windows)
    /// - 変える: self.windows
    pub(super) fn invalidate_family(&mut self, hwnd: Hwnd) -> Option<()> {
        let window = self.windows.get_mut(&hwnd)?;
        let (width, height) = window.client.size();
        window.update.replace(Region::rect(Area::at(0, 0, i64::from(width), i64::from(height))));
        window.erase = true;
        for child in super::family::descendants(self, hwnd) {
            if let Some(area) = self.child_area(child).filter(|area| !area.is_empty())
                && let Some(entry) = self.windows.get_mut(&child)
            {
                entry.update.replace(Region::rect(area));
                entry.erase = true;
            }
        }
        Some(())
    }

    /// Z 順の先頭へ置く。WS_EX_TOPMOST の無いウィンドウは WS_EX_TOPMOST のものの後ろ。
    ///
    /// # 契約
    /// - 後: 同じ組 (WS_EX_TOPMOST か否か) の先頭にあり、他の並びは保つ。重なりの先頭 ([`User::fronted`]) も組ごと動かす @test(topmost_windows_stay_in_front)
    /// - 変える: self.desktop
    pub(super) fn raise(&mut self, hwnd: Hwnd) {
        let topmost = |target: Hwnd| self.windows.get(&target).is_some_and(|window| window.ex_style & super::frame::WS_EX_TOPMOST != 0);
        let front = if topmost(hwnd) { 0 } else { self.desktop.zorder.iter().filter(|other| **other != hwnd && topmost(**other)).count() };
        self.desktop.zorder.retain(|entry| *entry != hwnd);
        self.desktop.zorder.insert(front.min(self.desktop.zorder.len()), hwnd);
        self.fronted(hwnd, false);
    }

    /// ウィンドウ `hwnd` のいちばん上の親 (親の無いウィンドウは自分)。
    ///
    /// # 契約
    /// - 拒む: ウィンドウか、先祖のどれかが無ければ `None`
    /// - 後: 親を辿った先の、親の無いウィンドウ @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn root(&self, hwnd: Hwnd) -> Option<Hwnd> {
        let mut at = hwnd;
        loop {
            match self.windows.get(&at)?.family {
                Family::Top | Family::Owned { .. } => return Some(at),
                Family::Child { parent, .. } => at = parent,
            }
        }
    }

    /// 子のウィンドウ `hwnd` が描く、いちばん上の親の面の中の場所。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウか、親の無いウィンドウ (自分の面へ描く) なら `None`
    /// - 後: 両方のクライアントの画面の長方形から求めた場所 @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn shared(&self, hwnd: Hwnd) -> Option<Shared> {
        let root = self.root(hwnd)?;
        if root == hwnd {
            return None;
        }
        let (child, parent) = (self.windows.get(&hwnd)?.client, self.windows.get(&root)?.client);
        let offset = (i64::from(child.left).saturating_sub(i64::from(parent.left)), i64::from(child.top).saturating_sub(i64::from(parent.top)));
        Some(Shared { root, offset, size: child.size(), root_size: parent.size() })
    }

    /// 画面の全体を、ウィンドウ `hwnd` のクライアントの座標にしたもの。
    ///
    /// # 契約
    /// - 拒む: ウィンドウが無ければ `None`
    /// - 後: 左上がクライアントの左上の負、大きさが画面の大きさの矩形 @test(sake::guests fulldraw::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn screen_area(&self, hwnd: Hwnd) -> Option<Area> {
        let window = self.windows.get(&hwnd)?;
        let (width, height) = self.desktop.screen.size();
        Some(Area::at(0i64.saturating_sub(i64::from(window.client.left)), 0i64.saturating_sub(i64::from(window.client.top)), i64::from(width), i64::from(height)))
    }

    /// 領域 `region` (ウィンドウ `hwnd` のクライアントの座標) の、画面に入る所。ウィンドウの DC も BeginPaint の更新の矩形も画面から
    /// はみ出さない (Windows 実機 guest/fulldraw.golden の dc・paint)。
    ///
    /// # 契約
    /// - 後: `region` と、画面をクライアントの座標にしたものの重なり。無いウィンドウは `region` のまま @test(sake::guests fulldraw::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn on_screen(&self, hwnd: Hwnd, region: &Region) -> Region {
        self.screen_area(hwnd).map_or_else(|| region.clone(), |screen| region.intersect(screen))
    }

    /// 子のウィンドウ `hwnd` のクライアントのうち描ける所 (子のクライアントの座標): 全ての先祖のクライアントの中。隠れた子は空。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウか、親の無いウィンドウ (描ける範囲を狭めない) なら `None`
    /// - 後: 自分か先祖のどれかが隠れていれば空、他は子のクライアントと全ての先祖のクライアントの重なり @test(sake::guests ctlpaint::the_default_host_matches_windows)
    #[must_use]
    pub(super) fn child_area(&self, hwnd: Hwnd) -> Option<Area> {
        let window = self.windows.get(&hwnd)?;
        let Family::Child { parent, .. } = window.family else { return None };
        if !super::family::shown(self, hwnd) {
            return Some(Area::at(0, 0, 0, 0));
        }
        let (left, top) = (i64::from(window.client.left), i64::from(window.client.top));
        let (width, height) = window.client.size();
        let mut area = Area::at(0, 0, i64::from(width), i64::from(height));
        let mut above = Some(parent);
        while let Some(entry) = above.and_then(|next| self.windows.get(&next)) {
            let (width, height) = entry.client.size();
            let origin = (i64::from(entry.client.left).saturating_sub(left), i64::from(entry.client.top).saturating_sub(top));
            area = area.intersect(Area::at(origin.0, origin.1, i64::from(width), i64::from(height)));
            above = match entry.family {
                Family::Child { parent, .. } => Some(parent),
                Family::Top | Family::Owned { .. } => None,
            };
        }
        Some(area)
    }
}

#[cfg(test)]
pub(super) mod tests;
#[cfg(kani)]
mod proofs;
