//! 木を辿る問い合わせの性質。

use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::{Point, Rect};
use sake_host::screen::Screen;
use sake_text::Wide;
use sake_winapi::args::{Flags, Hwnd};
use sake_winapi::step::{Answer, Halt};

use super::{TopWindows, Tree, get_ancestor, get_top_window, is_child};
use crate::stray::{ComboLists, ImeNumbers, Strays};
use crate::testing::thread_of;
use crate::window::{DESKTOP, Family, Life, NewWindow};
use crate::windows::Windows;

/// 開く一覧も IME のウィンドウも無く、重なりの順の先頭が `Some` の状態。
struct Fixed(Option<Hwnd>);

impl ComboLists for Fixed {
    fn combo_list(&self, _: Hwnd) -> bool {
        false
    }
}

impl ImeNumbers for Fixed {
    fn ime_window(&self, _: Hwnd) -> bool {
        false
    }
}

impl TopWindows for Fixed {
    fn front(&self) -> Option<Hwnd> {
        self.0
    }
}

/// `i` 番目のウィンドウのハンドル。
fn handle(i: usize) -> Hwnd {
    Hwnd(u32::try_from(i).unwrap_or(0).wrapping_add(1).wrapping_mul(2))
}

/// `i` 番目のウィンドウは、`parents[i]` が `Some(p)` なら p (i より前) の子、他は最上位。
fn forest(parents: &[Option<usize>]) -> Windows {
    let mut windows = Windows::default();
    let mut surfaces = WindowSurfaces::new(Screen::Xga);
    let at = Rect { left: 0, top: 0, right: 1, bottom: 1 }.wrapped(Point { x: 0, y: 0 });
    for (i, parent) in parents.iter().enumerate() {
        let family = match parent {
            Some(p) => Family::Child { parent: handle(*p), id: 0 },
            None => Family::Top,
        };
        let children = parents.iter().enumerate().filter(|(_, p)| **p == Some(i)).map(|(child, _)| handle(child)).collect();
        let new = NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: false, text: Wide::default(), life: Life::Alive, family, children };
        windows.open(&mut surfaces, handle(i), new);
    }
    windows
}

fn trees() -> impl Strategy<Value = Vec<Option<usize>>> {
    prop::collection::vec(prop::option::of(any::<prop::sample::Index>()), 1..8).prop_map(|raw| raw.into_iter().enumerate().map(|(i, p)| p.filter(|_| i > 0).map(|p| p.index(i))).collect())
}

/// `i` の先祖 (近い順)。
fn above_of(parents: &[Option<usize>], i: usize) -> Vec<usize> {
    let mut found = Vec::new();
    let mut at = i;
    while let Some(Some(up)) = parents.get(at) {
        found.push(*up);
        at = *up;
    }
    found
}

fn value(answer: Result<Answer, Halt>) -> Option<u32> {
    answer.ok().map(|answer| answer.value)
}

fn tree<'a>(windows: &'a Windows, fixed: &'a Fixed) -> Tree<'a> {
    Tree { windows, strays: Strays { combo: fixed, ime: fixed }, top: fixed }
}

proptest! {
    /// GA_PARENT は親かデスクトップ、GA_ROOT と GA_ROOTOWNER (持ち主が無いとき) は先祖の一番上。
    #[test]
    fn ancestors_stop_where_the_chain_of_parents_ends(parents in trees(), pick in any::<prop::sample::Index>()) {
        let (windows, fixed) = (forest(&parents), Fixed(None));
        let i = pick.index(parents.len());
        let chain = above_of(&parents, i);
        let parent = chain.first().map_or(DESKTOP, |p| handle(*p).0);
        let root = chain.last().map_or(handle(i).0, |p| handle(*p).0);
        prop_assert_eq!(value(get_ancestor(tree(&windows, &fixed), (handle(i), Flags(1)))), Some(parent));
        prop_assert_eq!(value(get_ancestor(tree(&windows, &fixed), (handle(i), Flags(2)))), Some(root));
        prop_assert_eq!(value(get_ancestor(tree(&windows, &fixed), (handle(i), Flags(3)))), Some(root));
        prop_assert_eq!(value(get_ancestor(tree(&windows, &fixed), (handle(i), Flags(4)))), Some(0));
    }

    /// IsChild は先祖の組でだけ真になる。
    #[test]
    fn a_window_is_a_child_of_exactly_its_ancestors(parents in trees(), a in any::<prop::sample::Index>(), b in any::<prop::sample::Index>()) {
        let (windows, fixed) = (forest(&parents), Fixed(None));
        let (a, b) = (a.index(parents.len()), b.index(parents.len()));
        let expected = u32::from(above_of(&parents, b).contains(&a));
        prop_assert_eq!(value(is_child(tree(&windows, &fixed), (handle(a), handle(b)))), Some(expected));
    }

    /// GetTopWindow は NULL とデスクトップで重なりの先頭、他は最初の子。
    #[test]
    fn the_top_window_is_the_front_or_the_first_child(parents in trees(), pick in any::<prop::sample::Index>()) {
        let windows = forest(&parents);
        let i = pick.index(parents.len());
        let fixed = Fixed(Some(handle(i)));
        let first = parents.iter().position(|p| *p == Some(i)).map_or(0, |c| handle(c).0);
        prop_assert_eq!(value(get_top_window(tree(&windows, &fixed), (handle(i),))), Some(first));
        for asked in [0, DESKTOP] {
            prop_assert_eq!(value(get_top_window(tree(&windows, &fixed), (Hwnd(asked),))), Some(handle(i).0));
        }
    }
}

#[test]
fn an_unknown_window_answers_zero() {
    let (windows, fixed) = (forest(&[None]), Fixed(None));
    let unknown = Hwnd(0x999);
    assert_eq!(value(get_ancestor(tree(&windows, &fixed), (unknown, Flags(1)))), Some(0));
    assert_eq!(value(is_child(tree(&windows, &fixed), (handle(0), unknown))), Some(0));
    assert_eq!(value(get_top_window(tree(&windows, &fixed), (unknown,))), Some(0));
}
