//! 並べ方の性質の試験。

use proptest::prelude::*;

use super::layout::{Frame, KNOWN, Letter, NOCLIP, lay};
use super::quads::quads;
use super::runs::{Kind, drawable, split};
use super::shape;
use crate::font::operation::draw::kern;
use crate::font::atlas::Loaded;

/// 空白の字の番号。
const SPACE: u16 = 3;

fn unit() -> impl Strategy<Value = u16> {
    prop_oneof![4 => 0x41_u16..0x7B, 2 => Just(0x20), 1 => Just(0x0D), 1 => Just(0x0A), 1 => Just(0x09), 1 => Just(0x2D)]
}

fn text() -> impl Strategy<Value = Vec<u16>> {
    proptest::collection::vec(unit(), 0..40).prop_map(|units| units.into_iter().filter(|unit| drawable(*unit)).collect())
}

fn letters(units: &[u16]) -> Vec<Letter> {
    units.iter().map(|unit| Letter { glyph: if *unit == 0x20 { SPACE } else { *unit }, advance: i32::from(unit.rem_euclid(7)).saturating_add(4) }).collect()
}

fn frame() -> impl Strategy<Value = Frame> {
    (0..50_i32, 0..50_i32, 1..200_i32, 1..100_i32, any::<u32>()).prop_map(|(left, top, width, height, flags)| Frame {
        rect: Some([left, top, left.saturating_add(width), top.saturating_add(height)]),
        flags: flags & KNOWN,
        height: 16,
        tab: 64,
    })
}

proptest! {
    #[test]
    fn the_runs_cover_the_text_in_order(units in text()) {
        if let Some(runs) = split(&units) {
            let mut at = 0;
            for run in &runs {
                prop_assert_eq!(run.start, at);
                prop_assert!(run.end > run.start);
                at = run.end;
            }
            prop_assert_eq!(at, units.len());
        }
    }

    #[test]
    fn returns_take_no_glyph(units in text()) {
        if let Some(runs) = split(&units) {
            let shaped = shape(&runs, &letters(&units), SPACE);
            let returns = runs.iter().filter(|run| run.kind == Kind::Return).map(|run| run.end.saturating_sub(run.start)).sum::<usize>();
            prop_assert_eq!(shaped.map(|shaped| shaped.letters.len()), units.len().checked_sub(returns));
        }
    }

    #[test]
    fn the_lines_keep_the_order_and_add_their_advances(units in text(), frame in frame()) {
        let Some(runs) = split(&units) else { return Ok(()) };
        let Some(shaped) = shape(&runs, &letters(&units), SPACE) else { return Ok(()) };
        let Some((shaped, laid)) = lay(shaped, &frame) else { return Ok(()) };
        // 改行だけの行は、前の行の改行の分まで除くので、終わりが始めより前になる (幅 0)。
        let mut at = 0;
        for line in &laid.lines {
            prop_assert!(line.first >= at);
            let sum = shaped.letters.get(line.first..line.end.max(line.first)).map(|letters| letters.iter().map(|letter| letter.advance).sum::<i32>());
            prop_assert_eq!(sum, Some(line.width));
            at = line.first;
        }
        let [left, top, right, bottom] = laid.measured();
        prop_assert_eq!([right.saturating_sub(left), bottom.saturating_sub(top)], [laid.block[2], laid.block[3]]);
        prop_assert_eq!(Some(laid.block[2]), Some(laid.lines.iter().map(|line| line.width).max().unwrap_or(0)));
    }

    #[test]
    fn clipped_quads_stay_inside_the_rectangle(units in text(), frame in frame()) {
        let Some(runs) = split(&units) else { return Ok(()) };
        let Some(shaped) = shape(&runs, &letters(&units), SPACE) else { return Ok(()) };
        let Some((shaped, laid)) = lay(shaped, &frame) else { return Ok(()) };
        let frame = Frame { flags: frame.flags & !NOCLIP, ..frame };
        let loaded = |_| Some(Loaded { texture: 1, area: [0, 0, 9, 17], cell: [-1, 1] });
        let Some([left, top, right, bottom]) = frame.rect else { return Ok(()) };
        for quad in quads(&shaped.letters, &laid, &frame, loaded) {
            let [x0, y0, x1, y1] = quad.source;
            // 位置は切る前の箱の中心なので、左上は中心を引いて戻す。
            let at = [quad.position[0].saturating_sub(quad.center[0]) / 2, quad.position[1].saturating_sub(quad.center[1]) / 2];
            prop_assert!(at[0] >= left && at[1] >= top);
            let end = [at[0].saturating_add(x1.saturating_sub(x0)), at[1].saturating_add(y1.saturating_sub(y0))];
            prop_assert!(end[0] <= right && end[1] <= bottom);
        }
    }
}

proptest! {
    #[test]
    fn kerning_adds_to_each_advance(units in text(), adds in proptest::collection::vec(-5..5_i32, 0..40)) {
        let mut found = letters(&units);
        let before = found.clone();
        kern(&mut found, &adds);
        for (at, (after, before)) in found.iter().zip(&before).enumerate() {
            prop_assert_eq!(after.advance, before.advance.saturating_add(adds.get(at).copied().unwrap_or(0)));
        }
    }
}
