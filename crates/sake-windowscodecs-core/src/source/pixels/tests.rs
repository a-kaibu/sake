use proptest::prelude::*;
use sake_image::{Format, Held, Size, Turn};
use sake_ordered::BTreeMap;


use super::*;
use std::rc::Rc;
use sake_image::{Interpolation, Scaler};
use crate::foreign::Scaled;
use crate::bitmap::{Bitmap, Pixels};
use crate::lock::Locks;
use crate::object::{Face, Object};
use crate::refusal::{Refusal, code};
use crate::source::Objects;
use crate::testing::{blank_word, guest, holding};
use crate::grid::Grid;
use crate::source::rows::Rows;
use crate::turned::Plan;

const THIS: u32 = 0x1000;
const OUT: u32 = 0x4000;
const WHOLE: Size = Size { width: 4, height: 3 };

fn placed() -> Objects {
    let mut objects = Objects::default();
    let bitmap = Bitmap { size: WHOLE, format: Format::Bgra32, resolution: [0; 4], palette: None, locks: Locks::Free, pixels: Pixels::Held(crate::bitmap::Held { at: 8, stride: 16 }) };
    objects.insert(Face::Bitmap, THIS, Object::Bitmap(bitmap));
    objects
}

proptest! {
    #[test]
    fn the_rectangle_is_checked_before_copying(stride in 0_u32..32, size in 0_u32..64, out in prop_oneof![Just(0_u32), Just(OUT)]) {
        let (mut objects, mut memory) = (placed(), blank_word(OUT));
        let args = (ComObject(THIS), Va::new(0), DataLength(stride), DataLength(size), Va::new(out));
        let Ok(Step::Ask(Wanted::Elsewhere(call), next)) = CopyPixels::start(holding(&mut objects, &mut memory), args) else { panic!("先に殻に聞かない") };
        prop_assert_eq!(call.this, THIS);
        let resumed = CopyPixels::resume(holding(&mut objects, &mut memory), next, Supplied::Own);
        let answer = match resumed {
            Ok(Step::Done(answer)) => Some(answer.value),
            _ => None,
        };
        let copied = matches!(resumed, Ok(Step::Ask(Wanted::Copy { format: Format::Bgra32, .. }, _)));
        if out == 0 {
            prop_assert_eq!(answer, Some(code(Refusal::InvalidArgument)));
        } else if stride < 16 {
            prop_assert_eq!(answer, Some(code(Refusal::InvalidArgument)));
        } else if size < stride.saturating_mul(2).saturating_add(16) {
            prop_assert_eq!(answer, Some(code(Refusal::InsufficientBuffer)));
        } else {
            prop_assert!(copied);
        }
    }
}

proptest! {
    #[test]
    fn turned_rows_change_only_their_pixels(width in 1_u32..5, height in 1_u32..5) {
        let turn = Turn::of_options(1);
        let under = Size { width, height };
        let plan = Plan::new(turn, Format::Bgra32, [0, 0, height.cast_signed(), width.cast_signed()], under);
        let (mut objects, mut memory) = (Objects::default(), BTreeMap::default());
        memory.extend((0x1000_u32..0x1200).map(|at| (at, 1_u8)));
        memory.extend((OUT..OUT + 0x200).map(|at| (at, 0xcc_u8)));
        let copying = Copying { source: THIS, plan, out: OUT, stride: 32, block: 0x1000, done: 0 };
        let written = turned_out(&mut holding(&mut objects, &mut memory).guest, copying);
        prop_assert!(written.is_ok());
        let past = memory.iter().filter(|&(&at, _)| at >= OUT && at.wrapping_sub(OUT) % 32 >= height.saturating_mul(4)).all(|(_, &byte)| byte == 0xcc);
        prop_assert!(past);
    }
}

proptest! {
    #[test]
    fn a_row_is_rounded_up_to_bytes(width in 0_u32..1000) {
        prop_assert_eq!(row_len(Format::BlackWhite, width), usize::try_from(width.div_ceil(8)).map_err(|_| Refusal::ValueOverflow));
        prop_assert_eq!(row_len(Format::Bgr24, width), usize::try_from(width.saturating_mul(3)).map_err(|_| Refusal::ValueOverflow));
    }
}

proptest! {
    #[test]
    fn the_padding_bits_are_kept(old in any::<u8>(), new in any::<u8>(), width in 1_u32..8) {
        let (mut objects, mut memory) = (Objects::default(), BTreeMap::default());
        memory.insert(OUT, old);
        let written = pasted(&mut holding(&mut objects, &mut memory).guest, Va::new(OUT), &[new], (Format::BlackWhite, width), false);
        prop_assert!(written.is_ok());
        let kept = 0xff_u8 >> width;
        prop_assert_eq!(memory.get(&OUT).copied(), Some((old & kept) | (new & !kept)));
    }

    #[test]
    fn a_finished_copy_answers_the_source(result in any::<u32>()) {
        let (mut objects, mut memory) = (Objects::default(), BTreeMap::default());
        let reading = Reading { this: THIS, words: [0, 0, 1, 1], out: OUT, stride: 4, block: 0, done: 0 };
        prop_assert!(scaled_out(&mut holding(&mut objects, &mut memory), reading, result).is_err());
    }
}

proptest! {
    #[test]
    fn a_scaler_gives_back_its_source_first(source in 1_u32.., transform in any::<u32>()) {
        let scaler = Scaler::new(Interpolation::Nearest, Format::Bgra32, None, WHOLE, WHOLE).expect("同じ大きさは作れる");
        let scaled = Scaled { source, scaler: Rc::new(scaler), held: Held::default(), broken: false, transform };
        let held = scaled.held_references();
        prop_assert_eq!(held.first().copied(), Some(source));
        prop_assert_eq!(held.len(), if transform == 0 { 1 } else { 2 });
    }
}

proptest! {
    #[test]
    fn rows_land_on_their_lines(lines in prop::collection::vec(prop::array::uniform8(any::<u8>()), 1..5), gap in 0_u32..8) {
        let mut memory = BTreeMap::default();
        memory.extend((OUT..OUT + 0x100).map(|at| (at, 0xcc_u8)));
        let rows = Rows { bytes: lines.concat(), whole: true };
        let stride = gap.saturating_add(8);
        laid(&mut guest(&mut memory), &rows, (Format::Bgra32, 2), Grid { at: OUT, stride }).unwrap();
        for (line, y) in lines.iter().zip(0_u32..) {
            let start = OUT.saturating_add(y.saturating_mul(stride));
            let written = crate::testing::bytes(&memory, start, 8);
            prop_assert_eq!(written, line.to_vec());
        }
    }
}
