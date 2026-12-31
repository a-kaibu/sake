use super::paint::erase;
use sake_geom::Size;
use super::{Band, Change, Notice, Placed, Rebar, Step, Styles, added, auto_break, child_size, client_width, framed, height, height_change, information, outer_height, outer_size, placing, rows, style, tall};
use super::etched;
use super::{Hit, hit, mouse};
use sake_geom::Point;
use super::{Drawing, custom_draw, released_capture};
use proptest::prelude::*;
use sake_geom::Rect;

fn held(widths: &[i32], version6: bool) -> Rebar {
    let bands = widths.iter().map(|&width| Band { child: 1, style: 0x100, width, wanted: width, height: 22 }).collect();
    Rebar { bands, version6, ..Rebar::default() }
}

#[test]
fn only_the_measured_style() {
    assert_eq!(style(0x5680_0649, false), Some(0x5680_0649));
    assert_eq!(style(0x5680_0649, true), Some(0x5600_0649));
    assert_eq!(style(0x5600_0000, true), None);
}

#[test]
fn the_edge_is_two_pixels() {
    let window = Rect { left: 0, top: 0, right: 0, bottom: 4 };
    assert_eq!(framed(window, 0x5680_0649), Rect { left: 2, top: 2, right: -2, bottom: 2 });
    assert_eq!(framed(window, 0x5600_0649), window);
    assert_eq!(outer_height(22, 0x5680_0649), 26);
    assert_eq!(outer_height(22, 0x5600_0649), 22);
    assert_eq!(client_width(window, 0x5680_0649), -4);
    assert_eq!(outer_size(window, 22, 0x5680_0649), [0, 26]);
    assert_eq!(added(Styles { window: 0x5680_0649, created: 0x5680_0649, kept: 0x5600_0649 }), 0x5600_0649);
    assert_eq!(tall(window), 4);
}

#[test]
fn notices_carry_the_band_and_its_rectangles() {
    let notice = Notice { from: 7, id: 0 };
    let placed = Placed { row: 0, band: Rect { left: 2, top: 0, right: 75, bottom: 22 }, child: Rect { left: 2, top: 0, right: 71, bottom: 22 } };
    assert_eq!(child_size(notice, 1, &placed), [7, 0, 0xFFFF_FCB9, 1, 0, 2, 0, 71, 22, 2, 0, 75, 22]);
    assert_eq!(height_change(notice), [7, 0, 0xFFFF_FCC1]);
    assert_eq!(released_capture(notice), [7, 0, 0xFFFF_FFF0]);
    let found = Hit { item: 1, code: 3 };
    assert_eq!(mouse(notice, found, Point { x: 4, y: -1 }), [7, 0, 0xFFFF_FFF2, 1, 0, 4, u32::MAX, 3]);
    let drawing = Drawing { stage: 3, dc: 5, rect: [1, 2, 3, 4] };
    assert_eq!(custom_draw(notice, drawing), [7, 0, 0xFFFF_FFF4, 3, 5, 1, 2, 3, 4, 0, 0, 0]);
    let band = Band { child: 9, style: 0x100, width: 69, wanted: 69, height: 22 };
    assert_eq!(auto_break(notice, 1, &band), [7, 0, 0xFFFF_FCAB, 1, 0, 0, 1, 0x100, 1]);
    assert_eq!(placing(Rect { left: 2, top: 0, right: 71, bottom: 22 }), [2, 0, 69, 22]);
    assert_eq!(information(&band, 0x1000)[1], (0x1020, 9));
}

proptest::proptest! {
    /// 枠は四辺を同じだけ縮め、高さを直した後のクライアントは帯の高さになる。
    #[test]
    fn the_frame_surrounds_the_bar(width in 0i32..2000, tall in 0i32..2000, bordered in proptest::bool::ANY, left in 0u32..500, extent in 0u32..500) {
        let style = if bordered { 0x5680_0649 } else { 0x5600_0649 };
        let [outer_width, outer] = outer_size(Rect { left: 0, top: 0, right: width, bottom: 0 }, tall, style);
        proptest::prop_assert_eq!(outer_width.cast_signed(), width);
        proptest::prop_assert_eq!(outer.cast_signed(), outer_height(tall, style));
        let window = Rect { left: 0, top: 0, right: width, bottom: outer.cast_signed() };
        let client = framed(window, style);
        proptest::prop_assert_eq!(client.bottom.wrapping_sub(client.top), tall);
        proptest::prop_assert_eq!(client.right.wrapping_sub(client.left), client_width(window, style));
        let child = Rect { left, top: left, right: left.wrapping_add(extent), bottom: left.wrapping_add(extent) };
        proptest::prop_assert_eq!(placing(child), [left, left, extent, extent]);
        let band = Band { child: 1, style: 0x100, width, wanted: width, height: tall };
        proptest::prop_assert!(information(&band, left).iter().all(|&(at, _)| (8..0x50).contains(&at.wrapping_sub(left))));
    }

    /// 帯は自分の幅より狭くならず、同じ行の帯は重ならない。
    #[test]
    fn bands_keep_their_width_and_do_not_overlap(widths in proptest::collection::vec(1i32..300, 0..6), width in -4i32..700, version6 in proptest::bool::ANY) {
        let bar = held(&widths, version6);
        let placed = bar.place(width);
        proptest::prop_assert_eq!(placed.len(), widths.len());
        for (one, &own) in placed.iter().zip(&widths) {
            proptest::prop_assert!(one.band.right.wrapping_sub(one.band.left) >= own.wrapping_add(4));
        }
        for pair in placed.windows(2) {
            let [before, after] = pair else { continue };
            let apart = if before.row == after.row { before.band.right < after.band.left } else { before.band.bottom < after.band.top };
            proptest::prop_assert!(apart);
        }
        let rows = rows(&placed);
        let tall = i32::try_from(rows).unwrap().wrapping_mul(24).wrapping_sub(2).max(0);
        proptest::prop_assert_eq!(height(&placed), tall);
    }

    /// 並べ直しは帯ごとに子の知らせを送り、高さを直すときはもう一度送る。
    #[test]
    fn steps_announce_every_band(widths in proptest::collection::vec(1i32..300, 1..6), width in 0i32..700, version6 in proptest::bool::ANY, taller in proptest::bool::ANY, resize in proptest::bool::ANY) {
        let bar = held(&widths, version6);
        let steps = bar.steps(&bar.place(width), Change { height: taller, resize });
        let sizes = steps.iter().filter(|step| matches!(step, Step::ChildSize(_))).count();
        let passes = if taller || resize { 2 } else { 1 };
        proptest::prop_assert_eq!(sizes, widths.len().wrapping_mul(passes));
        proptest::prop_assert_eq!(steps.contains(&Step::HeightChange), taller);
        proptest::prop_assert_eq!(steps.contains(&Step::Resize), resize);
    }
}

#[test]
fn a_wanting_band_takes_the_spare_width() {
    let mut bar = Rebar { version6: true, ..Rebar::default() };
    assert!(!bar.wanting() && bar.fits(5000));
    bar.bands.push(Band { child: 1, style: 0x100, width: 24, wanted: 24, height: 22 });
    bar.bands.push(Band { child: 2, style: 0x100, width: 30, wanted: 1000, height: 21 });
    assert!(bar.wanting() && bar.fits(396) && !bar.fits(1001));
    let placed = bar.place(396);
    assert_eq!(placed.iter().map(|one| (one.band.left, one.band.right)).collect::<Vec<_>>(), [(2, 30), (34, 396)]);
}

proptest::proptest! {
    /// cx が cxMinChild より大きい帯があるときだけ、幅が cx を超えると収まらない。
    #[test]
    fn a_band_wants_up_to_its_width(least in 0i32..500, more in 0i32..500, width in 0i32..1500) {
        let mut bar = Rebar::default();
        bar.bands.push(Band { child: 1, style: 0x100, width: least, wanted: least.wrapping_add(more), height: 22 });
        proptest::prop_assert_eq!(bar.wanting(), more > 0);
        proptest::prop_assert_eq!(bar.fits(width), more == 0 || width <= least.wrapping_add(more));
    }
}

#[test]
fn the_ground_is_painted_first() {
    let one = Placed { row: 0, band: Rect { left: 0, top: 0, right: 40, bottom: 22 }, child: Rect { left: 0, top: 0, right: 36, bottom: 22 } };
    let client = Size { width: 100, height: 22 };
    let fills = erase(&[one], client, false).unwrap();
    assert_eq!(fills.first().map(|fill| fill.rect), Some(Rect { left: 0, top: 0, right: 100, bottom: 22 }));
    assert_eq!(erase(&[], client, false), None);
}

proptest::proptest! {
    /// どの置き方でも、塗るものはクライアントの幅を越えず、縦は行の下の線の 2 行までに収まる。
    #[test]
    fn the_ground_stays_inside(width in 100i32..900, sizes in proptest::collection::vec((10i32..80, 16i32..30), 1..5), version6 in proptest::bool::ANY) {
        let mut bar = Rebar { version6, ..Rebar::default() };
        for (own, tall) in sizes {
            bar.bands.push(Band { child: 1, style: 0x100, width: own, wanted: own, height: tall });
        }
        let placed = bar.place(width);
        let bottom = height(&placed);
        let client = Size { width, height: bottom };
        if let Some(fills) = erase(&placed, client, version6) {
            for fill in fills {
                proptest::prop_assert!(fill.rect.right <= width.saturating_add(4) && fill.rect.bottom <= bottom.saturating_add(2));
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn the_border_stays_inside_the_window(width in 4i32..2000, height in 4i32..2000) {
        let window = Rect { left: 10, top: 20, right: 10_i32.saturating_add(width), bottom: 20_i32.saturating_add(height) };
        prop_assert!(etched(window, 0x5600_0649).is_none());
        for fill in etched(window, 0x5680_0649).unwrap() {
            let inside = fill.rect.left >= 0 && fill.rect.top >= 0 && fill.rect.right <= width && fill.rect.bottom <= height;
            prop_assert!(inside);
        }
    }

    #[test]
    fn a_hit_names_a_band_that_holds_the_point(widths in prop::collection::vec(1i32..80, 0..5), width in 0i32..300, x in -5i32..320, y in -5i32..80) {
        let bar = held(&widths, false);
        let placed = bar.place(width);
        let found = hit(&placed, Point { x, y });
        if found.code == 1 {
            prop_assert_eq!(found.item, u32::MAX);
        } else {
            let band = placed[usize::try_from(found.item).unwrap()].band;
            let inside = y >= band.top && y <= band.bottom && x >= 0 && x <= band.right;
            prop_assert!(inside);
        }
    }
}
