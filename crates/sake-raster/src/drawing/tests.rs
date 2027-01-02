//! 溜めた命令を後でまとめて塗った画素が、命令ごとに塗った画素と同じことを確かめる。

use std::rc::Rc;

use proptest::prelude::*;

use super::{Address, Blend, Corner, Drawing, Dye, Filter, HEAVIEST, MOST, Mesh, Mixing, RECENT, Shade, Sheet, Stroke, Triangle};
use crate::geom::{Rect, Size};

/// 試す面の幅と高さ。
const SIZE: (u16, u16) = (7, 5);

/// 面に掛ける一手。
#[derive(Clone, Debug)]
enum Step {
    /// 矩形を塗る。
    Fill(Rect<u32>, u32),
    /// 三角形を描く。
    Add(Stroke),
    /// 画素を直に書く。
    Write(usize, u8),
}

/// 面の中の空でない矩形。面の全体も同じくらい出る。
fn part() -> impl Strategy<Value = Rect<u32>> {
    let (width, height) = (u32::from(SIZE.0), u32::from(SIZE.1));
    prop_oneof![
        Just(Rect { left: 0, top: 0, right: width, bottom: height }),
        (0..width, 0..height).prop_flat_map(move |(left, top)| (Just(left), Just(top), left.saturating_add(1)..=width, top.saturating_add(1)..=height).prop_map(|(left, top, right, bottom)| Rect { left, top, right, bottom })),
    ]
}

/// 画素の元の色。
fn shade() -> impl Strategy<Value = Shade> {
    let mixing = prop_oneof![Just(Mixing::Fine), Just(Mixing::Whole), Just(Mixing::Levels([31, 63, 31, 1]))];
    let sheet = (prop::collection::vec(any::<u8>(), 16), any::<bool>(), any::<bool>(), any::<bool>(), mixing).prop_map(|(texels, alpha, wrap, linear, mixing)| Sheet {
        width: 2,
        height: 2,
        texels: Rc::new(texels),
        alpha,
        address: [if wrap { Address::Wrap } else { Address::Clamp }; 2],
        filter: if linear { Filter::Linear } else { Filter::Point },
        mixing,
    });
    prop_oneof![
        Just(Shade::Diffuse),
        any::<[u8; 4]>().prop_map(Shade::Flat),
        (sheet, any::<[u8; 4]>(), any::<[u8; 4]>()).prop_map(|(sheet, tint, glow)| Shade::Texture { sheet, dye: Dye { tint, glow } }),
    ]
}

/// 面の全てへ描く、頂点 `corners` の三角形。
fn placed(corners: [Corner; 3]) -> Option<Triangle> {
    Mesh::new(&corners, Rect { left: 0, top: 0, right: u32::from(SIZE.0), bottom: u32::from(SIZE.1) })?.triangle([0, 1, 2], true)
}

/// 面からはみ出す所にも頂点の在る三角形。
fn triangle() -> impl Strategy<Value = Triangle> {
    let corner = (-3i16..10, -3i16..8, any::<[u8; 4]>(), 0u8..3, 0u8..3).prop_map(|(x, y, color, u, v)| Corner { x: i64::from(x).saturating_mul(256), y: i64::from(y).saturating_mul(256), place: [f32::from(x), f32::from(y)], color, glow: [0; 4], uv: [f32::from(u), f32::from(v)] });
    prop::array::uniform3(corner).prop_filter_map("面積の無い三角形", placed)
}

/// 一手。
fn step() -> impl Strategy<Value = Step> {
    let blend = prop_oneof![Just(Blend::Replace), Just(Blend::Sum), Just(Blend::Over), Just(Blend::Glow), Just(Blend::Veil)];
    prop_oneof![
        1 => (part(), any::<u32>()).prop_map(|(part, color)| Step::Fill(part, color)),
        1 => (0..140usize, any::<u8>()).prop_map(|(at, value)| Step::Write(at, value)),
        3 => (triangle(), shade(), blend, proptest::option::of(any::<u8>()), part()).prop_map(|(triangle, shade, blend, floor, clip)| Step::Add(Stroke::Triangle { triangle, shade, blend, floor, clip })),
    ]
}

/// 面の全ての画素を塗る手か、命令を溜める手。画素を直に書く手は、貸している間には無い。
fn device_step() -> impl Strategy<Value = Step> {
    step().prop_filter("画素を直に書く手", |step| !matches!(step, Step::Write(..)))
}

/// 一手を面 `drawing` に溜める。
fn apply(drawing: &mut Drawing, step: &Step) {
    match step {
        Step::Fill(part, color) => drawing.fill(*part, *color),
        Step::Add(stroke) => drawing.add(stroke.clone()),
        Step::Write(at, value) => drawing.write(|pixels| pixels[*at] = *value),
    }
}

proptest! {
    /// どこで画素を読んでも、最後の画素は命令ごとに塗ったものと同じ。途中で見せた面は、後の命令で変わらず、四つ目のバイトだけが 0 になる。
    #[test]
    fn deferred_strokes_paint_the_same_pixels(steps in prop::collection::vec((step(), any::<bool>()), 0..12), alpha: bool) {
        let mut late = Drawing::new(Size { width: SIZE.0, height: SIZE.1 }, alpha);
        let mut early = late.clone();
        let mut shown = Vec::new();
        prop_assert_eq!(late.bytes(), 7 * 5 * 4);
        for (step, read) in &steps {
            apply(&mut late, step);
            apply(&mut early, step);
            let pixels = early.pixels();
            prop_assert_eq!(pixels.len(), early.bytes());
            if let Step::Fill(part, color) = step {
                let places = (0..u32::from(SIZE.1)).flat_map(|y| (0..u32::from(SIZE.0)).map(move |x| (x, y)));
                for ((x, y), pixel) in places.zip(pixels.as_chunks::<4>().0) {
                    let inside = (part.left..part.right).contains(&x) && (part.top..part.bottom).contains(&y);
                    prop_assert!(!inside || *pixel == color.to_le_bytes());
                }
            }
            shown.push((late.shown(), pixels.clone()));
            if *read {
                prop_assert_eq!(late.pixels(), pixels);
            }
        }
        prop_assert_eq!(&sake_save::read::<Drawing>(&sake_save::write(&late)), &Ok(late.clone()));
        prop_assert_eq!(&late, &early);
        for (seen, pixels) in shown {
            let mut pixels = Rc::unwrap_or_clone(pixels);
            for [_, _, _, spare] in pixels.as_chunks_mut::<4>().0 {
                *spare = 0;
            }
            prop_assert_eq!(seen.into_pixels(), pixels);
        }
    }
}

/// 限りを超えて溜めた命令と、限りを超えるテクスチャを持つ命令は、その時に塗って手放す。同じテクスチャは一度だけ数える。
#[test]
fn a_long_list_is_painted() {
    let place = |x: i16, y: i16| Corner { x: i64::from(x).saturating_mul(256), y: i64::from(y).saturating_mul(256), place: [f32::from(x), f32::from(y)], color: [9; 4], glow: [0; 4], uv: [0.0; 2] };
    let triangle = placed([place(0, 0), place(9, 0), place(0, 9)]).unwrap();
    let clip = Rect { left: 0, top: 0, right: 1, bottom: 1 };
    let mut drawing = Drawing::new(Size { width: SIZE.0, height: SIZE.1 }, false);
    let flat = Stroke::Triangle { triangle, shade: Shade::Flat([1, 2, 3, 4]), blend: Blend::Replace, floor: None, clip };
    for _ in 0..MOST {
        drawing.add(flat.clone());
    }
    assert_eq!(drawing.strokes.len(), MOST);
    drawing.add(flat);
    assert!(drawing.strokes.is_empty());
    let textured = |texels: &Rc<Vec<u8>>| {
        let sheet = Sheet { width: 1024, height: 4096, texels: Rc::clone(texels), alpha: false, address: [Address::Clamp; 2], filter: Filter::Point, mixing: Mixing::Fine };
        Stroke::Triangle { triangle, shade: Shade::Texture { sheet, dye: Dye { tint: [255; 4], glow: [0; 4] } }, blend: Blend::Replace, floor: None, clip }
    };
    let texels = Rc::new(vec![7; HEAVIEST / 4]);
    for _ in 0..RECENT {
        drawing.add(textured(&texels));
    }
    assert_eq!((drawing.strokes.len(), drawing.held), (RECENT, HEAVIEST / 4));
    for _ in 0..4 {
        assert!(!drawing.strokes.is_empty());
        drawing.add(textured(&Rc::new(texels.to_vec())));
    }
    assert_eq!((drawing.strokes.len(), drawing.held, Rc::strong_count(&texels)), (0, 0, 1));
    assert_eq!(drawing.into_pixels().first_chunk::<8>(), Some(&[7, 7, 7, 0, 0, 0, 0, 0]));
}

proptest! {
    /// 貸している間の塗りと描画は、返した画素を面に直に書いてから行ったものと同じ画素になる。貸している間に保存しても同じ。
    #[test]
    fn strokes_made_on_a_loan_land_on_the_returned_pixels(before in prop::collection::vec(step(), 0..6), during in prop::collection::vec(device_step(), 0..6), returned in prop::collection::vec(any::<u8>(), 140), alpha: bool) {
        let mut lent = Drawing::new(Size { width: SIZE.0, height: SIZE.1 }, alpha);
        for step in &before {
            apply(&mut lent, step);
        }
        let mut direct = lent.clone();
        prop_assert_eq!(lent.lend(), direct.pixels());
        direct.write(|pixels| pixels.copy_from_slice(&returned));
        for step in &during {
            apply(&mut lent, step);
            apply(&mut direct, step);
        }
        let mut loaded = sake_save::read::<Drawing>(&sake_save::write(&lent)).unwrap();
        prop_assert!(!lent.give_back(vec![0; 3]));
        prop_assert!(lent.give_back(returned.clone()));
        prop_assert!(loaded.give_back(returned));
        let expected = direct.pixels();
        prop_assert_eq!(lent.pixels(), expected.clone());
        prop_assert_eq!(loaded.pixels(), expected);
    }
}
