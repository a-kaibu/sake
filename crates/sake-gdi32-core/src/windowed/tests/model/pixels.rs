//! 見本の画素: 読む・書く・文字を覚える・画面に重ねる。

use sake_geom::{Rect, Size};

use super::{BARE, Model, PIXEL, Pixel, Text, cells, empty, holds, inside, on_screen};
use crate::windowed::{Pane, Reach};
use sake_winapi::args::Hwnd;

impl Model {
    /// `pane` の中の位置 `at` の画素。
    pub fn pixel(&self, pane: Pane, at: (i32, i32)) -> Option<Pixel> {
        let rect = self.rect(pane)?;
        let screen = on_screen(rect, at);
        let root = self.windows.get(&self.root(pane.window())?)?;
        if holds(rect, screen) && holds(root.client, screen) {
            return Some(root.canvas.get(&inside(root.client, screen)).copied().unwrap_or_default());
        }
        let marks = match pane {
            Pane::Whole(_) if holds(rect, screen) => &root.border.as_ref()?.marks,
            Pane::Whole(_) | Pane::Client(_) => return Some([0; PIXEL]),
        };
        Some(marks.get(&at).copied().unwrap_or(BARE))
    }

    /// `pane` の全ての画素 (上の行から)。
    pub fn pixels(&self, pane: Pane) -> Option<Vec<u8>> {
        self.root(pane.window())?;
        cells(self.rect(pane)?).into_iter().map(|at| self.pixel(pane, at)).collect::<Option<Vec<_>>>().map(|pixels| pixels.concat())
    }

    /// 面を作って、`pane` の中の `at` を `pixel` にする。
    pub fn put(&mut self, pane: Pane, pixels: &[((i32, i32), Pixel)]) {
        let (Some(rect), Some(root)) = (self.rect(pane), self.root(pane.window())) else { return };
        let Some(root) = self.windows.get_mut(&root) else { return };
        for &(at, pixel) in pixels {
            let screen = on_screen(rect, at);
            if holds(root.client, screen) {
                root.canvas.insert(inside(root.client, screen), pixel);
            } else if let (Pane::Whole(_), Some(border)) = (pane, root.border.as_mut()) {
                let before = if pixel == BARE { border.marks.remove(&at) } else { border.marks.insert(at, pixel) };
                border.unshown |= before.unwrap_or(BARE) != pixel;
            }
        }
    }

    /// `hwnd` の描く先の面を作り、書けたなら描いた印を付ける。ウィンドウか先祖が無ければ偽。
    pub fn touch(&mut self, hwnd: Hwnd, wrote: bool) -> bool {
        let Some(root) = self.root(hwnd).and_then(|root| self.windows.get_mut(&root)) else { return false };
        root.painted |= !empty(root.client);
        root.drawn |= wrote;
        true
    }

    /// 長方形 `area` の今の画素。描ける幅からはみ出れば `None`。
    fn seen(&self, hwnd: Hwnd, area: Rect<i32>) -> Option<Vec<Pixel>> {
        let pane = Pane::Client(hwnd);
        if area.left < 0 || area.top < 0 || i64::from(area.right) > i64::from(self.drawable(pane).width) {
            return None;
        }
        cells(area).into_iter().map(|at| self.pixel(pane, on_screen(area, at))).collect()
    }

    pub fn wrote(&mut self, hwnd: Hwnd, area: Rect<i32>, name: u16) {
        let Some(pixels) = self.seen(hwnd, area) else { return };
        let still: Vec<Text> = self.windows.get(&hwnd).into_iter().flat_map(|window| &window.texts).filter(|old| {
            let shared = cells(old.area).into_iter().filter(|&at| holds(area, on_screen(old.area, at))).count();
            shared < cells(old.area).len() && (shared == 0 || self.legible(hwnd, old))
        }).cloned().collect();
        if let Some(window) = self.windows.get_mut(&hwnd) {
            window.texts = still;
            window.texts.push(Text { area, name, pixels });
        }
    }

    fn legible(&self, hwnd: Hwnd, text: &Text) -> bool {
        self.seen(hwnd, text.area).as_ref() == Some(&text.pixels)
    }

    pub fn texts(&self, hwnd: Hwnd) -> Vec<(Rect<i32>, u16)> {
        self.windows.get(&hwnd).into_iter().flat_map(|window| &window.texts).filter(|text| self.legible(hwnd, text)).map(|text| (text.area, text.name)).collect()
    }

    /// 大きさ `size` の画面に、`front_first` の見えるウィンドウを奥から重ねた画素。
    pub fn screen(&self, size: Size<u32>, front_first: &[Hwnd]) -> Vec<u8> {
        let screen = Rect { left: 0, top: 0, right: size.width.cast_signed(), bottom: size.height.cast_signed() };
        cells(screen).into_iter().flat_map(|at| {
            let top = front_first.iter().filter_map(|hwnd| self.windows.get(hwnd)).find(|window| window.reach == Reach::Shown && window.painted && window.parent.is_none() && holds(window.client, at));
            top.and_then(|window| window.canvas.get(&inside(window.client, at)).copied()).unwrap_or_default()
        }).collect()
    }
}
