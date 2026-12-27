//! 全ての形式の単位と、右の端の先。

use super::*;

/// 面の全ての形式。
fn any_format() -> impl Strategy<Value = Format> {
    const CELLS: [Cell; 11] = [Cell::Bits1, Cell::Bits2, Cell::Bits4, Cell::Bits8, Cell::Bits16, Cell::Bits24, Cell::Bits32, Cell::Pair, Cell::Planar, Cell::Block8, Cell::Block16];
    prop::sample::select(Format::COLORS.into_iter().chain(CELLS.map(Format::Raw)).collect::<Vec<_>>())
}

/// 形式 `format` の、単位を `[左, 上, 幅, 高さ]` だけ取る矩形。
fn units(format: Format, [left, top, wide, tall]: [u8; 4], nudge: i32) -> Rect {
    let Unit { width, height, .. } = format.unit();
    let across = |at: u8| i32::try_from(width).unwrap_or(0).wrapping_mul(at.into());
    let down = |at: u8| i32::try_from(height).unwrap_or(0).wrapping_mul(at.into());
    Rect { left: across(left), top: down(top), right: across(left).wrapping_add(across(wide)), bottom: down(top).wrapping_add(down(tall)).wrapping_add(nudge) }
}

proptest! {
    /// 画素が一つずつ並ぶ形式は、二つ以上の画素の行と列が、画素の大きさの倍数と行の数そのままになる形式。
    #[test]
    fn flat_formats_lay_out_single_pixels(format in any_format(), width in 2..64u32, height in 2..64u32) {
        let single = format.row(width) == width.checked_mul(format.bytes()) && format.rows(height) == Some(height);
        prop_assert_eq!(format.is_flat(), single);
    }

    /// 変換しない転送は、単位ごとのバイトをそのまま写し、他のバイトは変えない。
    #[test]
    fn units_are_copied_as_bytes(format in any_format(), [across, down, column, row] in prop::array::uniform4(0..4u8), [wide, tall] in [1..4u8, 1..4u8], seed: u8) {
        let Unit { width, height, bytes } = format.unit();
        let (source, plane) = (Plane::surface(Size { width: width.wrapping_mul(7), height: height.wrapping_mul(7) }, format), Plane::surface(Size { width: width.wrapping_mul(9), height: height.wrapping_mul(8) }, format));
        let (Some(source), Some(plane)) = (source, plane) else { return Err(TestCaseError::fail("面")) };
        let length = |plane: Plane| usize::try_from(plane.bytes()).unwrap_or(0);
        let src: Vec<u8> = (0..length(source)).map(|at| at.wrapping_mul(7).to_le_bytes()[0] ^ seed).collect();
        let old: Vec<u8> = (0..length(plane)).map(|at| at.wrapping_mul(13).to_le_bytes()[0]).collect();
        let (from, to) = (units(format, [across, down, wide, tall], 0), units(format, [column, row, wide, tall], 0));
        let mut dst = old.clone();
        prop_assert_eq!(copy_units(&mut dst, plane, to, &src, source, from), Some(()));
        let unit = |plane: Plane, x: u8, y: u8| {
            let start = plane.offset(Point { x: width.wrapping_mul(x.into()), y: height.wrapping_mul(y.into()) }).and_then(|at| usize::try_from(at).ok()).unwrap_or(usize::MAX);
            start..start.saturating_add(usize::try_from(bytes).unwrap_or(0))
        };
        let mut expected = old;
        for y in 0..tall {
            for x in 0..wide {
                expected[unit(plane, column.wrapping_add(x), row.wrapping_add(y))].copy_from_slice(&src[unit(source, across.wrapping_add(x), down.wrapping_add(y))]);
            }
        }
        prop_assert!(dst == expected);
    }

    /// 大きさか形式が違うか、面の外か、単位の途中の矩形は写さず、転送先も変えない。
    #[test]
    fn partial_units_are_refused(format in any_format(), other in any_format(), case in 0..8u8) {
        let Unit { width, height, .. } = format.unit();
        let Some(plane) = Plane::surface(Size { width: width.wrapping_mul(4), height: height.wrapping_mul(4) }, format) else { return Err(TestCaseError::fail("面")) };
        let whole = units(format, [0, 0, 2, 2], 0);
        let source = if case == 0 { Plane::surface(Size { width: 64, height: 64 }, other).unwrap_or(plane) } else { plane };
        let length = |plane: Plane| usize::try_from(plane.bytes()).unwrap_or(0);
        let (src, mut dst) = (vec![1; length(source)], vec![0; length(plane)]);
        let half = Rect { left: 1, right: whole.right.wrapping_add(1), ..whole };
        let low = Rect { top: 1, bottom: whole.bottom.wrapping_add(1), ..whole };
        let (to, from) = match case {
            1 => (whole, units(format, [0, 0, 2, 1], 0)),
            2 => (units(format, [3, 0, 2, 2], 0), whole),
            3 => (whole, units(format, [0, 3, 2, 2], 0)),
            4 => (half, whole),
            5 => (whole, half),
            6 => (low, whole),
            7 => (whole, low),
            _ => (whole, whole),
        };
        let refused = match case {
            0 => format != other,
            1..=3 => true,
            4 | 5 => width > 1,
            _ => height > 1,
        };
        prop_assert_eq!(copy_units(&mut dst, plane, to, &src, source, from).is_none(), refused);
        prop_assert!(!refused || dst.iter().all(|byte| *byte == 0));
    }
}

#[test]
fn pixels_beyond_the_right_edge_are_the_next_row() {
    // 幅 3 の 16 ビットの面は一行 8 バイト (1 画素ぶんの余白がある)。右の端の先は、余白と次の行へ続く。
    let Some(plane) = Plane::surface(Size { width: 3, height: 2 }, Format::Rgb565) else { panic!("面を作れる") };
    let mut bytes = vec![0; 16];
    assert_eq!(plane.put_beyond_right(&mut bytes, [4, 0], 0x1234), Some(()));
    assert_eq!(plane.get(&bytes, Point { x: 0, y: 1 }), Some(0x1234));
    assert_eq!(plane.beyond_right(&bytes, [4, 0]), Some(0x1234));
    assert_eq!(plane.beyond_right(&bytes, [8, 0]), None);
    assert_eq!(plane.put_beyond_right(&mut bytes, [8, 0], 1), None);
}
