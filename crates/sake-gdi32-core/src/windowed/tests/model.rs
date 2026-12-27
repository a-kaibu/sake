//! 面の表の見本: 画素を一つずつ辞書で持つ素朴な表。任意の列で [`crate::windowed::WindowSurfaces`] と同じ答えになることを確かめる。

use sake_ordered::BTreeMap;

use sake_geom::{Rect, Size};

use crate::windowed::{Pane, Reach};
use crate::shared::PIXEL;
use sake_winapi::args::Hwnd;

mod pixels;

/// 一つの画素。
pub type Pixel = [u8; PIXEL];

/// 枠の描いていない画素。
const BARE: Pixel = [0, 0, 0, 0xFF];

/// 画面の書き換えの周期 (ナノ秒)。1 秒に 64 回。
const PERIOD: u64 = 15_625_000;

/// ホストへ見せた一枚: クライアントの面か枠。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// クライアントの面。
    Client(Picture),
    /// 枠。
    Border(Picture),
}

/// 見せた長方形とその画素。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub window: u32,
    pub rect: Rect<i32>,
    pub pixels: Vec<u8>,
}

/// 枠: 長方形と、描いた画素 (ウィンドウの左上から)。
#[derive(Clone, Debug)]
pub struct Border {
    rect: Rect<i32>,
    marks: BTreeMap<(i32, i32), Pixel>,
    unshown: bool,
}

/// 描いた文字の覚え: 長方形・名前と、描いた後の画素。
#[derive(Clone, Debug)]
pub struct Text {
    pub area: Rect<i32>,
    pub name: u16,
    pixels: Vec<Pixel>,
}

/// ウィンドウ。
#[derive(Clone, Debug)]
pub struct Window {
    client: Rect<i32>,
    parent: Option<Hwnd>,
    reach: Reach,
    /// 面を作ったか (作るまでは画面に出ない)。
    painted: bool,
    canvas: BTreeMap<(i32, i32), Pixel>,
    drawn: bool,
    border: Option<Border>,
    texts: Vec<Text>,
}

/// 見本の表。
#[derive(Clone, Debug, Default)]
pub struct Model {
    windows: BTreeMap<Hwnd, Window>,
    next: u64,
}

/// `rect` の中の画素の位置 (左上から、上の行から)。
pub fn cells(rect: Rect<i32>) -> Vec<(i32, i32)> {
    let (width, height) = extent(rect);
    (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).collect()
}

/// 幅と高さ。
pub const fn extent(rect: Rect<i32>) -> (i32, i32) {
    (rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top))
}

const fn holds(rect: Rect<i32>, (x, y): (i32, i32)) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

/// `rect` の中の位置 `(x, y)` の、画面の位置。
const fn on_screen(rect: Rect<i32>, (x, y): (i32, i32)) -> (i32, i32) {
    (rect.left.saturating_add(x), rect.top.saturating_add(y))
}

/// 画面の位置の、`rect` の中の位置。
const fn inside(rect: Rect<i32>, (x, y): (i32, i32)) -> (i32, i32) {
    (x.saturating_sub(rect.left), y.saturating_sub(rect.top))
}

const fn empty(rect: Rect<i32>) -> bool {
    let (width, height) = extent(rect);
    width <= 0 || height <= 0
}

impl Model {
    pub fn open(&mut self, hwnd: Hwnd, parent: Option<Hwnd>, client: Rect<i32>, reach: Reach) {
        self.windows.insert(hwnd, Window { client, parent, reach, painted: false, canvas: BTreeMap::new(), drawn: false, border: None, texts: Vec::new() });
    }

    pub fn close(&mut self, hwnd: Hwnd) {
        self.windows.remove(&hwnd);
    }

    pub fn place(&mut self, hwnd: Hwnd, client: Rect<i32>) {
        if let Some(window) = self.windows.get_mut(&hwnd) {
            let (width, height) = extent(client);
            window.canvas.retain(|&(x, y), _| x < width && y < height);
            window.painted &= !empty(client);
            window.client = client;
        }
        self.settle(hwnd);
    }

    pub fn frame(&mut self, hwnd: Hwnd, rect: Rect<i32>) -> bool {
        let Some(window) = self.windows.get_mut(&hwnd).filter(|window| window.parent.is_none()) else { return false };
        if window.border.is_none() {
            window.border = Some(Border { rect, marks: BTreeMap::new(), unshown: false });
        }
        self.place_frame(hwnd, rect);
        true
    }

    pub fn place_frame(&mut self, hwnd: Hwnd, rect: Rect<i32>) {
        let Some(border) = self.windows.get_mut(&hwnd).and_then(|window| window.border.as_mut()) else { return };
        border.unshown |= border.rect != rect && !border.marks.is_empty();
        if extent(border.rect) != extent(rect) {
            border.marks.clear();
        }
        border.rect = rect;
    }

    pub fn show(&mut self, hwnd: Hwnd, reach: Reach) {
        for (_, window) in self.windows.iter_mut().filter(|(at, _)| **at == hwnd) {
            window.reach = reach;
        }
    }

    pub fn settle(&mut self, hwnd: Hwnd) {
        if self.keeps_dc(hwnd) {
            self.show(hwnd, Reach::StyleSettled);
        }
    }

    pub fn keeps_dc(&self, hwnd: Hwnd) -> bool {
        self.windows.get(&hwnd).is_some_and(|window| window.reach == Reach::StyleHidden)
    }

    pub fn style_hidden(&self, hwnd: Hwnd) -> bool {
        self.keeps_dc(hwnd) || self.windows.get(&hwnd).is_some_and(|window| window.reach == Reach::StyleSettled)
    }

    /// `hwnd` から上の親までのウィンドウ。途中の親が無ければ `None`。
    fn line(&self, hwnd: Hwnd) -> Option<Vec<Hwnd>> {
        let above = match self.windows.get(&hwnd)?.parent {
            Some(parent) => self.line(parent)?,
            None => Vec::new(),
        };
        Some([vec![hwnd], above].concat())
    }

    fn root(&self, hwnd: Hwnd) -> Option<Hwnd> {
        self.line(hwnd)?.last().copied()
    }

    /// 画面の座標の長方形。
    pub fn rect(&self, pane: Pane) -> Option<Rect<i32>> {
        let window = self.windows.get(&pane.window())?;
        match pane {
            Pane::Client(_) => Some(window.client),
            Pane::Whole(_) => window.border.as_ref().map(|border| border.rect),
        }
    }

    /// 描ける大きさ (描けなければ 0)。
    pub fn drawable(&self, pane: Pane) -> Size<u32> {
        let hwnd = pane.window();
        let visible = self.line(hwnd).is_some_and(|line| line.iter().all(|at| self.windows.get(at).is_some_and(|window| window.reach == Reach::Shown)));
        let size = self.rect(pane).filter(|rect| !empty(*rect) && (visible || self.keeps_dc(hwnd))).map(Rect::size);
        size.map_or(Size { width: 0, height: 0 }, |(width, height)| Size { width, height })
    }

    pub fn redraw_same(&mut self, hwnd: Hwnd) {
        let Some(window) = self.windows.get_mut(&hwnd) else { return };
        window.drawn |= window.painted || window.border.is_some();
        if let Some(border) = &mut window.border {
            border.unshown |= !border.marks.is_empty();
        }
    }

    pub fn present(&mut self, hwnd: Hwnd) -> Vec<Sent> {
        let Some(root) = self.root(hwnd) else { return Vec::new() };
        let hidden = self.style_hidden(root);
        let pixels = self.pixels(Pane::Client(root));
        let Some(window) = self.windows.get_mut(&root) else { return Vec::new() };
        if !core::mem::take(&mut window.drawn) || hidden {
            return Vec::new();
        }
        let client = pixels.filter(|_| !empty(window.client)).map(|pixels| Sent::Client(Picture { window: root.0, rect: window.client, pixels }));
        let border = window.border.as_mut().and_then(|border| core::mem::take(&mut border.unshown).then_some(border)).map(|border| {
            let mark = |at| border.marks.get(&at).map_or([0; PIXEL], |&[blue, green, red, _]| [blue, green, red, 0xFF]);
            Sent::Border(Picture { window: root.0, rect: border.rect, pixels: cells(border.rect).into_iter().flat_map(mark).collect() })
        });
        client.into_iter().chain(border).collect()
    }

    /// 印を変えずに、画素のある全ての面を番号の順に見せる。
    pub fn present_all(&self) -> Vec<Sent> {
        let mut copy = self.clone();
        let roots: Vec<Hwnd> = self.windows.iter().filter(|(_, window)| window.parent.is_none()).map(|(&hwnd, _)| hwnd).collect();
        roots.into_iter().flat_map(|hwnd| {
            copy.redraw_same(hwnd);
            copy.present(hwnd)
        }).collect()
    }

    pub fn refreshed(&mut self, now: u64) -> Vec<Sent> {
        if now < self.next {
            return Vec::new();
        }
        self.next = now.saturating_add(PERIOD);
        let windows: Vec<Hwnd> = self.windows.keys().copied().collect();
        windows.into_iter().flat_map(|hwnd| self.present(hwnd)).collect()
    }

    pub fn next_refresh(&self) -> Option<u64> {
        self.windows.values().any(|window| window.drawn).then_some(self.next)
    }
}
