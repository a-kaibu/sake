//! 任意の列で、面の表が素朴な見本 ([`Model`]) と同じ答えになる。

use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};
use sake_host::screen::{Screen, Viewer};
use sake_host::Shown;
use sake_num::host_len;
use sake_winapi::args::Hwnd;

use self::acts::{Act, WINDOWS, act, bytes, painting, patterned, sent};
use super::model::{Model, Pixel, cells, extent};
use crate::windowed::{Pane, WindowSurfaces};
use crate::shared::PIXEL;
use crate::surface::{Area, Region};

mod acts;

/// 試す表と見本の組。
struct Pair {
    real: WindowSurfaces,
    model: Model,
    seen: [Option<Region>; 4],
    now: u64,
}

impl Pair {
    /// 模様 `seed` をクライアントの全体に描く。`takes` でなければ描き方が断る。
    fn painted(&mut self, hwnd: Hwnd, seed: u8, takes: bool) -> (Vec<u8>, bool) {
        let picture = self.model.rect(Pane::Client(hwnd)).into_iter().flat_map(|rect| painting(seed, rect)).collect::<Vec<_>>();
        let there = self.model.touch(hwnd, takes);
        if takes {
            self.model.put(Pane::Client(hwnd), &picture);
        }
        (bytes(&picture), there)
    }

    /// `act` を両方に行い、答えと見せた面が同じことを確かめる。
    fn run(&mut self, act: Act) -> Result<(), TestCaseError> {
        self.now = self.now.saturating_add(3_906_250);
        let mut outputs = Vec::new();
        let mut viewer = Viewer { now: kome::Instant::from_nanos(self.now), outputs: &mut outputs };
        let mut expected = Vec::new();
        match act {
            Act::Open(hwnd, parent, client, reach) => {
                self.real.close(hwnd);
                self.real.open(hwnd, parent, client, reach);
                self.model.open(hwnd, parent, client, reach);
                self.see(hwnd, None);
            }
            Act::Close(hwnd) => {
                self.real.close(hwnd);
                self.model.close(hwnd);
                self.see(hwnd, None);
            }
            Act::Place(hwnd, client) => {
                self.real.place(hwnd, client);
                self.model.place(hwnd, client);
            }
            Act::Frame(hwnd, rect) => prop_assert_eq!(self.real.frame(hwnd, rect), self.model.frame(hwnd, rect)),
            Act::PlaceFrame(hwnd, rect) => {
                self.real.place_frame(hwnd, rect);
                self.model.place_frame(hwnd, rect);
            }
            Act::Show(hwnd, reach) => {
                self.real.show(hwnd, reach);
                self.model.show(hwnd, reach);
            }
            Act::See(hwnd, seen) => {
                self.real.see(hwnd, seen.clone());
                let there = self.model.rect(Pane::Client(hwnd)).is_some();
                self.see(hwnd, seen.filter(|_| there));
            }
            Act::Settle(hwnd) => {
                self.real.settle(hwnd);
                self.model.settle(hwnd);
            }
            Act::Draw(hwnd, seed, takes) => {
                let (picture, there) = self.painted(hwnd, seed, takes);
                prop_assert_eq!(self.real.draw(hwnd, |canvas| draw(canvas, &picture, takes)), there.then(|| takes.then_some(()).ok_or(0)));
            }
            Act::DrawOver(hwnd, seed, takes) => {
                let (picture, there) = self.painted(hwnd, seed, takes);
                prop_assert_eq!(self.real.draw_over(&mut viewer, hwnd, |canvas| draw(canvas, &picture, takes)), there.then(|| takes.then_some(()).ok_or(0)));
                expected = if takes { self.model.present(hwnd) } else { Vec::new() };
            }
            Act::Hang(hwnd, seed) => {
                let (picture, there) = self.painted(hwnd, seed, true);
                prop_assert_eq!(self.real.hang(hwnd, Shown::Pixels(picture)).is_some(), there);
            }
            Act::HangOver(hwnd, seed) => {
                let (picture, there) = self.painted(hwnd, seed, true);
                prop_assert_eq!(self.real.hang_over(&mut viewer, hwnd, Shown::Pixels(picture)).is_some(), there);
                expected = self.model.present(hwnd);
            }
            Act::Cover(hwnd, seed) => {
                let (_, there) = self.painted(hwnd, seed, true);
                let covered = self.real.cover(hwnd, |row, left, pixels| {
                    for (x, pixel) in (left..).zip(pixels.as_chunks_mut::<PIXEL>().0) {
                        *pixel = patterned(seed, (i32::try_from(x).unwrap(), i32::try_from(row).unwrap()));
                    }
                });
                prop_assert_eq!(covered.is_some(), there);
            }
            Act::Write(pane, start, pixels) => self.write(pane, start, &pixels)?,
            Act::RedrawSame(hwnd) => {
                self.real.redraw_same(hwnd);
                self.model.redraw_same(hwnd);
            }
            Act::Present(hwnd) => {
                self.real.present(&mut viewer, hwnd);
                expected = self.model.present(hwnd);
            }
            Act::PresentAll => {
                self.real.present_all(&mut viewer);
                expected = self.model.present_all();
            }
            Act::Refresh => {
                self.real.refreshed(&mut viewer);
                expected = self.model.refreshed(self.now);
            }
            Act::Wrote(hwnd, area, name) => {
                self.real.wrote(hwnd, area, Some(vec![name]));
                self.model.wrote(hwnd, area, name);
            }
        }
        prop_assert_eq!(sent(outputs), expected);
        Ok(())
    }

    fn see(&mut self, hwnd: Hwnd, seen: Option<Region>) {
        self.seen[WINDOWS.iter().position(|at| *at == hwnd).unwrap()] = seen;
    }

    /// 画素 `start` 番目からの列を書く。
    fn write(&mut self, pane: Pane, start: usize, pixels: &[Pixel]) -> Result<(), TestCaseError> {
        let cells = self.model.rect(pane).into_iter().flat_map(cells).collect::<Vec<_>>();
        let to = cells.get(start..start.saturating_add(pixels.len()));
        let there = self.model.pixels(pane).is_some();
        if there && (to.is_some() || matches!(pane, Pane::Client(_))) {
            self.model.touch(pane.window(), to.is_some());
        } else if there {
            self.model.touch(pane.window(), false);
        }
        let expected = there && to.is_some();
        if let Some(to) = to.filter(|_| there) {
            self.model.put(pane, &to.iter().copied().zip(pixels.iter().copied()).collect::<Vec<_>>());
        }
        prop_assert_eq!(self.real.write(pane, start.saturating_mul(PIXEL), &pixels.concat()).is_some(), expected);
        Ok(())
    }

    /// 二つの見える状態が同じ。
    fn agrees(&mut self) -> Result<(), TestCaseError> {
        for (hwnd, seen) in WINDOWS.into_iter().zip(self.seen.clone()) {
            for pane in [Pane::Client(hwnd), Pane::Whole(hwnd)] {
                self.pane_agrees(pane)?;
            }
            prop_assert_eq!(self.real.seen(hwnd), seen.as_ref());
            prop_assert_eq!((self.real.keeps_dc(hwnd), self.real.style_hidden(hwnd)), (self.model.keeps_dc(hwnd), self.model.style_hidden(hwnd)));
            let extent = self.model.rect(Pane::Client(hwnd)).map(Rect::size).filter(|(width, height)| *width > 0 && *height > 0).map(|(width, height)| Size { width, height });
            prop_assert_eq!(self.real.client_extent(hwnd), extent);
            let read: Vec<_> = self.real.legible_of(hwnd).into_iter().map(|text| (text.area(), text.units.unwrap()[0])).collect();
            prop_assert_eq!(read, self.model.texts(hwnd));
        }
        let texts: Vec<_> = WINDOWS.into_iter().filter(|hwnd| !self.model.texts(*hwnd).is_empty()).collect();
        prop_assert_eq!(self.real.legible().into_iter().map(|(hwnd, _)| hwnd).collect::<Vec<_>>(), texts);
        prop_assert_eq!(self.real.next_refresh().map(kome::Instant::nanos), self.model.next_refresh());
        let size = Size { width: 7, height: 5 };
        prop_assert_eq!(self.real.screen_pixels(size, &WINDOWS), self.model.screen(size, &WINDOWS));
        Ok(())
    }

    fn pane_agrees(&mut self, pane: Pane) -> Result<(), TestCaseError> {
        let rect = self.model.rect(pane);
        prop_assert_eq!(self.real.origin(pane), rect.map(|rect| (rect.left, rect.top)));
        let drawable = self.model.drawable(pane);
        let layout = self.real.layout(pane);
        prop_assert_eq!(Size { width: layout.width(), height: layout.height() }, drawable);
        let area = Region::rect(self.real.area(pane));
        let whole = Rect { left: 0, top: 0, right: drawable.width.cast_signed(), bottom: drawable.height.cast_signed() };
        let around = Rect { left: 0, top: 0, right: 8, bottom: 8 };
        let clipped = self.real.on_screen(pane.window(), &Region::rect(Area::at(Point { x: 0, y: 0 }, Size { width: 8, height: 8 })));
        for (x, y) in cells(around) {
            let at = Point { x: i64::from(x), y: i64::from(y) };
            let on_screen = |rect: Option<Rect<i32>>| rect.is_none_or(|rect| (0..640).contains(&rect.left.saturating_add(x)) && (0..480).contains(&rect.top.saturating_add(y)));
            prop_assert_eq!(area.contains(at), cells(whole).contains(&(x, y)) && on_screen(rect), "{:?} ({}, {})", pane, x, y);
            if let Pane::Client(_) = pane {
                prop_assert_eq!(clipped.contains(at), on_screen(rect));
            }
        }
        let pixels = self.model.pixels(pane);
        let length = rect.map(extent).map_or(0, |(width, height)| host_len(width.unsigned_abs()).saturating_mul(host_len(height.unsigned_abs())).saturating_mul(PIXEL));
        prop_assert_eq!(self.real.pixels_in(pane, 0..length), pixels);
        Ok(())
    }
}

/// `takes` なら面に `picture` を写す。他は何も書かずに断る。
fn draw(canvas: &mut [u8], picture: &[u8], takes: bool) -> Result<(), u8> {
    if !takes {
        return Err(0);
    }
    canvas.copy_from_slice(picture);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// 作る・動かす・見せる・描く・文字を書く・ホストへ渡す任意の列で、画素・描ける所・見せた面が見本と同じ。
    #[test]
    fn any_order_agrees_with_the_naive_table(acts in prop::collection::vec(act(), 1..40)) {
        let mut pair = Pair { real: WindowSurfaces::new(Screen::Vga), model: Model::default(), seen: [const { None }; 4], now: 0 };
        for act in acts {
            pair.run(act)?;
            pair.agrees()?;
        }
        prop_assert_eq!(pair.real.screen(), Screen::Vga);
    }
}
