//! 重ねるウィンドウ (WS_EX_LAYERED) の指定と、ホストへ渡す画面の透け具合と抜く色 (Windows 実機 guest/layered.golden)。
//!
//! 指定の前の重ねるウィンドウは画面に出ない。抜く色の画素は画面に在る所 ([`sake_host::Frame::shape`]) から除くので、後ろが見える。

use sake_geom::{Rect, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use super::WindowSurfaces;

/// LWA_COLORKEY。
pub const LWA_COLORKEY: u32 = 1;
/// LWA_ALPHA。
pub const LWA_ALPHA: u32 = 2;

/// SetLayeredWindowAttributes の指定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Blend {
    /// 抜く色 (COLORREF)。
    pub key: u32,
    /// 不透明さ。
    pub alpha: u8,
    /// LWA_COLORKEY と LWA_ALPHA。
    pub flags: u32,
}

impl Blend {
    /// この指定の後に `asked` を渡した指定。
    ///
    /// # 契約
    /// - 後: 旗は `asked` の旗。色と不透明さは、その旗があれば `asked` のもの、無ければ前のもの @test(only_the_named_parts_change)
    #[must_use]
    pub const fn with(self, asked: Blend) -> Blend {
        Blend {
            key: if asked.flags & LWA_COLORKEY != 0 { asked.key } else { self.key },
            alpha: if asked.flags & LWA_ALPHA != 0 { asked.alpha } else { self.alpha },
            flags: asked.flags,
        }
    }

    /// 画面の不透明さ。
    ///
    /// # 契約
    /// - 後: LWA_ALPHA があればその不透明さ、無ければ 255 @test(only_the_named_parts_change)
    #[must_use]
    pub const fn opacity(self) -> u8 {
        if self.flags & LWA_ALPHA != 0 { self.alpha } else { u8::MAX }
    }

    /// 抜く色の画素の青・緑・赤。
    ///
    /// # 契約
    /// - 後: LWA_COLORKEY があれば色の下の三バイトを青・緑・赤の順にしたもの、無ければ `None` @test(only_the_named_parts_change)
    #[must_use]
    pub const fn keyed(self) -> Option<[u8; 3]> {
        let [red, green, blue, _] = self.key.to_le_bytes();
        if self.flags & LWA_COLORKEY != 0 { Some([blue, green, red]) } else { None }
    }
}

/// 幅と高さ `size` の画素 `pixels` (一画素 4 バイト) のうち、青・緑・赤が `key` でない画素を覆う長方形 (一行の続きごと)。
///
/// # 契約
/// - 後: 上の長方形を上の行から左の順に並べたもの @test(the_rows_cover_exactly_the_pixels_of_other_colors)
#[must_use]
pub fn unkeyed(size: Size<u32>, pixels: &[u8], key: [u8; 3]) -> Vec<Rect<i32>> {
    let across = sake_num::host_len(size.width).max(1);
    let mut rows = Vec::new();
    for (line, top) in pixels.as_chunks::<4>().0.chunks(across).zip(0..size.height.cast_signed()) {
        let mut start = None;
        let mut end = 0;
        for (&[blue, green, red, _], at) in line.iter().zip(0..) {
            let keyed = [blue, green, red] == key;
            if !keyed && start.is_none() {
                start = Some(at);
            }
            if keyed && let Some(left) = start.take() {
                rows.push(Rect { left, top, right: at, bottom: top.saturating_add(1) });
            }
            end = at.saturating_add(1);
        }
        if let Some(left) = start {
            rows.push(Rect { left, top, right: end, bottom: top.saturating_add(1) });
        }
    }
    rows
}

/// 二つの長方形の並び (それぞれ重ならない) の重なり。
///
/// # 契約
/// - 後: 両方に入る点を覆う長方形の並び @test(the_overlap_holds_the_points_of_both)
#[must_use]
pub fn overlap(first: &[Rect<i32>], second: &[Rect<i32>]) -> Vec<Rect<i32>> {
    first
        .iter()
        .flat_map(|one| {
            second.iter().filter_map(move |other| {
                let both = Rect { left: one.left.max(other.left), top: one.top.max(other.top), right: one.right.min(other.right), bottom: one.bottom.min(other.bottom) };
                (both.left < both.right && both.top < both.bottom).then_some(both)
            })
        })
        .collect()
}

/// 重ねるウィンドウごとの指定。指定の前は `None`。
#[derive(Debug, Default, Save)]
pub(super) struct Layers(
    BTreeMap<Hwnd, Option<Blend>>,
    /// 画面に出さない (DWM が隠した) ウィンドウ。
    BTreeMap<Hwnd, ()>,
);

/// 画面に出す形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// 重ねるウィンドウでない。
    Plain,
    /// 指定の前なので出さない。
    Unset,
    /// 指定の通りに出す。
    Blended(Blend),
}

impl Layers {
    pub(super) fn seen(&self, hwnd: Hwnd) -> Seen {
        match self.0.get(&hwnd) {
            None => Seen::Plain,
            Some(None) => Seen::Unset,
            Some(Some(blend)) => Seen::Blended(*blend),
        }
    }

    pub(super) fn close(&mut self, hwnd: Hwnd) {
        self.0.remove(&hwnd);
        self.1.remove(&hwnd);
    }

    /// 隠したウィンドウなら 0、他は指定 `blend` の不透明さ。
    pub(super) fn opacity(&self, hwnd: Hwnd, blend: Blend) -> u8 {
        if self.1.contains_key(&hwnd) { 0 } else { blend.opacity() }
    }
}

impl WindowSurfaces {
    /// いちばん上のウィンドウ `hwnd` を重ねるウィンドウにする (`layered` が偽なら戻す)。重ねるかが変わると指定は無くなる。
    ///
    /// # 契約
    /// - 後: 変わったら描いてある画素をもう一度見せる印を付ける。無いウィンドウと子は何も変えない @test(a_layered_window_waits_for_its_attributes)
    pub fn layer(&mut self, hwnd: Hwnd, layered: bool) {
        if self.windows.get(&hwnd).is_none_or(|surface| surface.parent.is_some()) || self.layers.0.contains_key(&hwnd) == layered {
            return;
        }
        if layered {
            self.layers.0.insert(hwnd, None);
        } else {
            self.layers.0.remove(&hwnd);
        }
        self.redraw_same(hwnd);
    }

    /// いちばん上のウィンドウ `hwnd` を画面から隠す (`veiled` が偽なら戻す)。変わったら描いてある画素をもう一度見せる印を付けて `true`。
    ///
    /// # 契約
    /// - 後: 隠した面の画面は不透明さ 0。無いウィンドウと子は何も変えず `false` @test(a_veiled_window_is_shown_clear)
    pub fn veil(&mut self, hwnd: Hwnd, veiled: bool) -> bool {
        if self.windows.get(&hwnd).is_none_or(|surface| surface.parent.is_some()) || self.layers.1.contains_key(&hwnd) == veiled {
            return false;
        }
        if veiled {
            self.layers.1.insert(hwnd, ());
        } else {
            self.layers.1.remove(&hwnd);
        }
        self.redraw_same(hwnd);
        true
    }

    /// ウィンドウ `hwnd` を画面に出す形。
    #[must_use]
    pub fn layering(&self, hwnd: Hwnd) -> Seen {
        self.layers.seen(hwnd)
    }

    /// 重ねるウィンドウ `hwnd` の指定に `asked` を渡し、描いてある画素をもう一度見せる印を付ける。
    ///
    /// # 契約
    /// - 後: 指定は前の指定 (無ければ全て 0) に [`Blend::with`] した物。重ねるウィンドウでなければ何も変えない @test(a_layered_window_waits_for_its_attributes)
    pub fn blend(&mut self, hwnd: Hwnd, asked: Blend) {
        let Some(blend) = self.layers.0.get_mut(&hwnd) else { return };
        *blend = Some(blend.absent(Absent::Omitted, Blend::default()).with(asked));
        self.redraw_same(hwnd);
    }
}

#[cfg(test)]
mod tests;
