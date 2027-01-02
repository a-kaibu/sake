use proptest::prelude::*;

use super::*;

proptest! {
    /// 入れ替える向きは源の大きさを入れ替え、SetSize を見ない。
    #[test]
    fn a_turned_picture_takes_its_size_from_the_source(options in 0_u32..32, width in 1_u32..100, height in 1_u32..100) {
        let turn = Some(Turn::of_options(options)).filter(|turn| !turn.keeps());
        let swaps = options & 1 == 1;
        let shown = view(turn, false, Size { width, height }).ok();
        let turned = if swaps { Size { width: height, height: width } } else { Size { width, height } };
        prop_assert_eq!(shown, Some(turned));
        prop_assert_eq!(view(turn, true, Size { width, height }).is_err(), swaps);
        let set = Size { width: 7, height: 7 };
        let asked = Asked { x: 0, y: 0, width: turned.width.cast_signed(), height: turned.height.cast_signed() };
        let size = sized(turn, Some(set), asked).ok();
        prop_assert_eq!(size, Some(if swaps { turned } else { set }));
    }

    /// 向きを変えないなら一行ずつ、変えるなら書く行の全てを読み、裏返す向きの矩形は源の反対の端から数える。
    #[test]
    fn turned_rows_are_read_at_once(options in 0_u32..32, width in 1_u32..50, height in 1_u32..50, left in 0_u32..60) {
        let turn = Some(Turn::of_options(options)).filter(|turn| !turn.keeps());
        let source = Size { width, height };
        let part = sake_image::Rect::whole(Size { width: 1, height: 1 });
        let (rows, lines) = counted(turn, part, left);
        prop_assert_eq!(rows, 1.min(left));
        prop_assert_eq!(lines, if turn.is_some() { rows } else { 1 });
        let job = Job { encoder: 0, source: 0, left: 0, top: 0, rows: 1, lines: 1, turn };
        let first = read(job, source, 1);
        // 左上の画素を見せる源の画素は、向きごとの四隅のどれか。
        let corner = match options & 3 {
            0 => (false, false),
            1 => (false, true),
            2 => (true, true),
            _ => (true, false),
        };
        let (across, down) = (corner.0 != (options & 8 != 0), corner.1 != (options & 16 != 0));
        let expected = Rect { x: if across { width.saturating_sub(1) } else { 0 }, y: if down { height.saturating_sub(1) } else { 0 }, size: part.size };
        prop_assert_eq!(first, Some(expected));
    }
}
