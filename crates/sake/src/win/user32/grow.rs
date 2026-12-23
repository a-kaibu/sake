//! 見えるウィンドウのクライアントが広がったときの面の画素と更新の領域 (MoveWindow で画面の全体へ広げる体験版 2199)。
//!
//! CS_HREDRAW と CS_VREDRAW の無いクラスの WM_NCCALCSIZE の既定の答え (0) では、Windows は前のクライアントの画素を
//! 新しいクライアントの左上へ写し、写した所の外だけを更新の領域にする。

use super::Window;
use crate::run::Screen;
use crate::win::gdi32::regions::{Mode, combine_scanline};
use crate::win::gdi32::surface::{Area, Region};
use crate::win::user32::Rect;

/// 面の 1 画素のバイト数。
const PIXEL: usize = 4;

/// 幅 `before` 画素の行の並び `old` を、幅 `width`・高さ `height` の並びへ左上をそろえて写す。写す元の無い画素は 0。
///
/// # 契約
/// - 後: 両方にある画素は同じ位置の `old` の値 (`old` の足りない所も 0)、他は 0 @kani(user_relaid_rows) @test(sake::guests fullwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (足りない所を 0 にする)
#[must_use]
#[flux_rs::spec(fn(&[u8], usize, usize, usize) -> Vec<u8>)]
pub(in crate::win::user32) fn relaid(old: &[u8], before: usize, width: usize, height: usize) -> Vec<u8> {
    let (from, to) = (before.saturating_mul(PIXEL), width.saturating_mul(PIXEL));
    let kept = from.min(to);
    let mut new = vec![0; to.saturating_mul(height)];
    if kept > 0 {
        for (target, source) in new.chunks_mut(to).zip(old.chunks(from)) {
            for (pixel, value) in target.iter_mut().zip(source.iter().take(kept)) {
                *pixel = *value;
            }
        }
    }
    new
}

/// 前のクライアントの大きさ `before` から広がった所の領域 (クライアントの座標、正規の並び)。
///
/// # 契約
/// - 後: 今の大きさ `now` の中の、前の大きさの外の点。前の更新の領域 `update` も (今の大きさの中だけ) 残る @test(sake::guests fullwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (領域を演算するだけ)
#[flux_rs::spec(fn(&Region, (u32, u32), (u32, u32)) -> Region)]
fn exposed(update: &Region, before: (u32, u32), now: (u32, u32)) -> Region {
    let area = |(width, height): (u32, u32)| [Area::at(0, 0, i64::from(width), i64::from(height))];
    let fresh = combine_scanline(&area(now), &area(before), Mode::Diff);
    let all = combine_scanline(fresh.areas(), update.areas(), Mode::Or);
    combine_scanline(all.areas(), &area(now), Mode::And)
}

/// ウィンドウ `window` のクライアントが、前の大きさ `before` から今の大きさへ広がったことを面と更新の領域へ写す。
///
/// # 契約
/// - 後: 面があれば画素を今の行の幅へ並べ直し ([`relaid`])、広がった所を更新の領域に足して消去を求める @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: window
///
/// 篩型で絞らない: 大きさはどの値でも (足りない所を 0 にする)
#[flux_rs::spec(fn(&mut Window, (u32, u32)))]
pub(in crate::win::user32) fn grown(window: &mut Window, before: (u32, u32)) {
    let now = window.client.size();
    window.canvas.reflow(before, now);
    window.update.replace(exposed(&window.update, before, now));
    window.erase = true;
}

/// 長方形の領域の矩形。
///
/// # 契約
/// - 後: 同じ四辺の矩形 @test(sake::guests formmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 四辺はどの値でも (写すだけ)
#[flux_rs::spec(fn(Rect) -> Area)]
pub(super) fn area(rect: Rect) -> Area {
    Area { left: i64::from(rect.left), top: i64::from(rect.top), right: i64::from(rect.right), bottom: i64::from(rect.bottom) }
}

/// ウィンドウの枠 (メニューの行を含む) のうち画面に見える所 (画面の座標、正規の並び)。
///
/// # 契約
/// - 後: `outer` の中の `client` の外の、`screen` の中の点 @test(sake::guests fullwin::the_default_host_matches_windows)
fn frame_on_screen(outer: Rect, client: Rect, screen: Rect) -> Region {
    let frame = combine_scanline(&[area(outer)], &[area(client)], Mode::Diff);
    combine_scanline(frame.areas(), &[area(screen)], Mode::And)
}

/// 外側 `outer` の中の `client` の外の点 (枠) が、`screen` に一つも無いか。
///
/// # 契約
/// - 後: 外側と画面の重なりが空か、全てクライアントの中なら真 @kani(user_frame_outside)
///
/// 篩型で絞らない: 長方形はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Rect, Rect, Rect) -> bool)]
fn frame_outside(outer: Rect, client: Rect, screen: Rect) -> bool {
    let (left, top) = (outer.left.max(screen.left), outer.top.max(screen.top));
    let (right, bottom) = (outer.right.min(screen.right), outer.bottom.min(screen.bottom));
    left >= right || top >= bottom || (client.left <= left && client.top <= top && right <= client.right && bottom <= client.bottom)
}

/// ウィンドウ `window` の枠が画面 `screen` に見えないか。
///
/// # 契約
/// - 後: 枠の点が画面に一つも無ければ真 ([`frame_outside`]) @test(sake::guests fullwin::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) fn frame_hidden(window: &Window, screen: Screen) -> bool {
    frame_outside(window.window, window.client, super::desktop::desktop_rect(screen))
}

/// ウィンドウの描き直す領域。
pub(in crate::win::user32) enum Repaint {
    /// ウィンドウの全体。
    Whole,
    /// 一部 (画面の座標、正規の並び)。
    Part(Region),
}

/// ウィンドウ `window` の描き直す領域 (枠と更新の領域の、画面 `screen` に見える所)。
///
/// # 契約
/// - 後: 枠の見える点と、クライアントの更新の領域の見える点。ウィンドウの長方形の全体になれば `Whole` (guest/drawbar.golden の bar) @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests drawbar::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) fn repaint(window: &Window, screen: Screen) -> Repaint {
    let screen = super::desktop::desktop_rect(screen);
    let update = window.update.offset(i64::from(window.client.left), i64::from(window.client.top));
    let shown = combine_scanline(update.areas(), &[area(screen)], Mode::And);
    let region = combine_scanline(shown.areas(), frame_on_screen(window.window, window.client, screen).areas(), Mode::Or);
    if region.areas() == [area(window.window)] { Repaint::Whole } else { Repaint::Part(region) }
}

#[cfg(kani)]
mod proofs;
