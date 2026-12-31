//! user32 の座標計算。入力の端と、96 DPI の Windows で測った枠の大きさを確かめる。

use sake_user32_core::template::Styles;
use sake_num::{Absent, OrAbsent};
use crate::{Point, Rect, desktop, frame, monitors};
use sake::run::Screen;

/// 既定の画面の長方形。
const SCREEN: Rect = desktop::desktop_rect(Screen::Xga);

/// i64 上で正確な和を求め、下位の 4 バイトを読む。
fn shifted(value: i32, delta: i64) -> i32 {
    let [a, b, c, d, ..] = i64::from(value).saturating_add(delta).to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

/// 画面の各軸を整数の画素列として走査し、実際に残る最初と最後の画素を調べる。
#[test]
fn exhaustive_monitor_edges() {
    let coords = |end: i32| [i32::MIN, -1, 0, 1, end.saturating_sub(1), end, end.saturating_add(1), i32::MAX];
    let corners = || coords(1024).into_iter().flat_map(|x| coords(768).into_iter().map(move |y| Point { x, y }));
    let pixels = |lo, hi, limit: i32| {
        let mut hits = (0..limit).filter(|p| (lo..hi).contains(p));
        let first = hits.next()?;
        Some((first, hits.next_back().absent(Absent::Empty, first).saturating_add(1)))
    };
    for a in corners() {
        let inside = (0..1024).contains(&a.x) && (0..768).contains(&a.y);
        assert_eq!(SCREEN.contains(a), inside);
        for b in corners() {
            let rect = Rect { left: a.x, top: a.y, right: b.x, bottom: b.y };
            let overlap = pixels(a.x, b.x, 1024).zip(pixels(a.y, b.y, 768));
            let expected = overlap.map(|((left, right), (top, bottom))| Rect { left, top, right, bottom });
            assert_eq!(sake_user32_core::monitors::clipped(SCREEN, rect), expected, "{rect:?}");
            let found = if a.x < b.x && a.y < b.y { expected.is_some() } else { inside };
            assert_eq!(monitors::on_screen(SCREEN, rect), found, "{rect:?}");
        }
    }
}

/// Windows 実機で WS_BORDER、WS_DLGFRAME、WS_THICKFRAME の全組を測った値。
/// ほかの様式 7 ビット、拡張 2 ビットも独立に変える。
#[test]
fn exhaustive_adjust_window_styles() {
    adjust_window_styles(frame::FrameEra::Padded, 8);
}

/// 求める Windows の版が 6.0 より古い実行ファイル (guest/framever400.golden) では、WS_CAPTION だけの枠が 3 になる。
#[test]
fn exhaustive_adjust_window_styles_before_six() {
    adjust_window_styles(frame::FrameEra::Thin, 3);
}

/// `era` での全ての様式の枠を、WS_CAPTION だけの枠の幅を `captioned` として確かめる。
fn adjust_window_styles(era: frame::FrameEra, captioned: i64) {
    let frames: [(u32, i64); 8] = [(0, 0), (0x40, 3), (0x80, 1), (0xc0, captioned), (4, 7), (0x44, 8), (0x84, 8), (0xc4, 8)];
    let rects = [
        Rect { left: 0, top: 0, right: 30, bottom: 100 },
        Rect { left: i32::MIN, top: i32::MIN, right: i32::MAX, bottom: i32::MAX },
        Rect { left: -2_147_483_646, top: -2_147_483_618, right: 2_147_483_640, bottom: 2_147_483_645 },
        Rect { left: i32::MAX, top: i32::MAX, right: i32::MIN, bottom: i32::MIN },
    ];
    for (flags, width) in frames {
        let mut rest = 0x960b_0000u32;
        loop {
            let style = rest | (flags << 16);
            for (extra, edge) in [(0, 0), (0x100, 0), (0x200, 2), (0x300, 2)] {
                for menu in [false, true] {
                    let border = width.saturating_add(edge);
                    let top = border.saturating_add(if flags >= 0xc0 { 23 } else { 0 }).saturating_add(if menu { 20 } else { 0 });
                    let insets = frame::insets("AdjustWindowRectEx", era, Styles { style, ex_style: extra }, menu).expect("測った様式");
                    for rect in rects {
                        let expected = Rect {
                            left: shifted(rect.left, border.saturating_neg()),
                            top: shifted(rect.top, top.saturating_neg()),
                            right: shifted(rect.right, border),
                            bottom: shifted(rect.bottom, border),
                        };
                        assert_eq!(insets.window(rect), expected, "style={style:#x} ex={extra:#x} menu={menu}");
                    }
                }
            }
            if rest == 0 {
                break;
            }
            rest = rest.wrapping_sub(1) & 0x960b_0000;
        }
    }
}
