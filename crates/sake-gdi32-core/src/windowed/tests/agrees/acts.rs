//! 面の表への操作と、その作り方。

use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};
use sake_host::Output;
use sake_winapi::args::Hwnd;

use crate::surface::{Area, Region};
use crate::windowed::tests::model::{Picture, Pixel, Sent, cells};
use crate::windowed::{Pane, Reach};

/// 表への一つの操作。
#[derive(Clone, Debug)]
pub enum Act {
    Open(Hwnd, Option<Hwnd>, Rect<i32>, Reach),
    Close(Hwnd),
    Place(Hwnd, Rect<i32>),
    Frame(Hwnd, Rect<i32>),
    PlaceFrame(Hwnd, Rect<i32>),
    Show(Hwnd, Reach),
    See(Hwnd, Option<Region>),
    Settle(Hwnd),
    Draw(Hwnd, u8, bool),
    DrawOver(Hwnd, u8, bool),
    Hang(Hwnd, u8),
    HangOver(Hwnd, u8),
    Cover(Hwnd, u8),
    Write(Pane, usize, Vec<Pixel>),
    RedrawSame(Hwnd),
    Present(Hwnd),
    PresentAll,
    Refresh,
    Wrote(Hwnd, Rect<i32>, u16),
}

/// 試すウィンドウの番号。
pub const WINDOWS: [Hwnd; 4] = [Hwnd(1), Hwnd(2), Hwnd(3), Hwnd(4)];

/// 一つ目 (いつも子でない) を多めに選び、同じウィンドウへの操作が続くようにする。
fn window() -> impl Strategy<Value = Hwnd> {
    prop_oneof![3 => Just(WINDOWS[0]), 4 => prop::sample::select(WINDOWS.to_vec())]
}

/// 画面の左上か右下 (640x480) にかかる、小さい長方形。
fn rect() -> impl Strategy<Value = Rect<i32>> {
    (prop::sample::select(vec![(0i32, 0i32), (0, 0), (0, 0), (637, 477)]), -3i32..4, -3i32..4, 0i32..5, 0i32..5).prop_map(|((x, y), left, top, width, height)| {
        let (left, top) = (x.saturating_add(left), y.saturating_add(top));
        Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) }
    })
}

fn text_area() -> impl Strategy<Value = Rect<i32>> {
    (-1i32..4, 0i32..4, 1i32..4, 1i32..3).prop_map(|(left, top, width, height)| Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

fn reach() -> impl Strategy<Value = Reach> {
    prop_oneof![8 => Just(Reach::Shown), 1 => Just(Reach::Hidden), 1 => Just(Reach::StyleHidden), 1 => Just(Reach::StyleSettled)]
}

/// 0 と、枠の描いていない画素 (0, 0, 0, 255) も出る。
fn pixel() -> impl Strategy<Value = Pixel> {
    prop_oneof![Just([0, 0, 0, 0]), Just([0, 0, 0, 0xFF]), any::<Pixel>()]
}

pub fn act() -> impl Strategy<Value = Act> {
    let open = (0usize..4, prop::option::of(0usize..4), rect(), reach()).prop_map(|(at, parent, client, reach)| {
        Act::Open(WINDOWS[at], parent.filter(|parent| *parent < at).map(|parent| WINDOWS[parent]), client, reach)
    });
    let pane = (window(), any::<bool>()).prop_map(|(hwnd, whole)| if whole { Pane::Whole(hwnd) } else { Pane::Client(hwnd) });
    let region = prop::option::of((-2i64..3, -2i64..3).prop_map(|(x, y)| Region::rect(Area::at(Point { x, y }, Size { width: 2, height: 2 }))));
    prop_oneof![
        4 => open,
        1 => window().prop_map(Act::Close),
        3 => (window(), rect()).prop_map(|(hwnd, client)| Act::Place(hwnd, client)),
        4 => (window(), rect()).prop_map(|(hwnd, rect)| Act::Frame(hwnd, rect)),
        2 => (window(), rect()).prop_map(|(hwnd, rect)| Act::PlaceFrame(hwnd, rect)),
        1 => (window(), reach()).prop_map(|(hwnd, reach)| Act::Show(hwnd, reach)),
        1 => (window(), region).prop_map(|(hwnd, seen)| Act::See(hwnd, seen)),
        1 => window().prop_map(Act::Settle),
        3 => (window(), any::<u8>(), any::<bool>()).prop_map(|(hwnd, seed, takes)| Act::Draw(hwnd, seed, takes)),
        1 => (window(), any::<u8>(), any::<bool>()).prop_map(|(hwnd, seed, takes)| Act::DrawOver(hwnd, seed, takes)),
        1 => (window(), any::<u8>()).prop_map(|(hwnd, seed)| Act::Hang(hwnd, seed)),
        1 => (window(), any::<u8>()).prop_map(|(hwnd, seed)| Act::HangOver(hwnd, seed)),
        1 => (window(), any::<u8>()).prop_map(|(hwnd, seed)| Act::Cover(hwnd, seed)),
        6 => (pane, 0usize..12, prop::collection::vec(pixel(), 0..5)).prop_map(|(pane, start, pixels)| Act::Write(pane, start, pixels)),
        1 => window().prop_map(Act::RedrawSame),
        2 => window().prop_map(Act::Present),
        4 => Just(Act::PresentAll),
        2 => Just(Act::Refresh),
        3 => (window(), text_area(), any::<u16>()).prop_map(|(hwnd, area, name)| Act::Wrote(hwnd, area, name)),
    ]
}

/// 模様 `seed` の、位置 `(x, y)` の画素。
pub const fn patterned(seed: u8, (x, y): (i32, i32)) -> Pixel {
    [seed, x.to_le_bytes()[0], y.to_le_bytes()[0], 0]
}

/// 長方形 `rect` の大きさの、模様 `seed` の一枚。
pub fn painting(seed: u8, rect: Rect<i32>) -> Vec<((i32, i32), Pixel)> {
    cells(rect).into_iter().map(|at| (at, patterned(seed, at))).collect()
}

pub fn bytes(painting: &[((i32, i32), Pixel)]) -> Vec<u8> {
    painting.iter().flat_map(|(_, pixel)| *pixel).collect()
}

/// ホストへの出力を、見本の形で読む。
pub fn sent(outputs: Vec<Output>) -> Vec<Sent> {
    let rect = |left: i32, top: i32, width: u32, height: u32| Rect { left, top, right: left.saturating_add_unsigned(width), bottom: top.saturating_add_unsigned(height) };
    outputs.into_iter().filter_map(|output| {
        if let Output::Frame(frame) = output {
            Some(Sent::Client(Picture { window: frame.window, rect: rect(frame.left, frame.top, frame.width, frame.height), pixels: frame.shown.pixels().to_vec() }))
        } else if let Output::Border(border) = output {
            Some(Sent::Border(Picture { window: border.window, rect: rect(border.left, border.top, border.width, border.height), pixels: border.shown.pixels().to_vec() }))
        } else {
            None
        }
    }).collect()
}
