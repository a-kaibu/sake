//! 源をたどる計算の性質。

use crate::source::{guest_source, own_facts};
use proptest::prelude::*;
use sake_image::{File, Format, Rect, Size, Turn};

use super::{Buffer, Objects, Unread, asked, facts, facts_of, framed, locks, placed, reads_guest, shot, streamed};
use crate::bitmap::{Bitmap, Pixels};
use crate::holds::Kind;
use crate::lock::Locks;
use crate::object::{Face, Object};
use crate::refusal::Refusal;
use crate::turning::{Clipper, Turner, Turning};

/// 番地 100 にビットマップ、200 にその切り抜き、300 にその向きを変えた物。
fn chain(size: Size, rect: Size, options: u32) -> Objects {
    let mut objects = Objects::default();
    let bitmap = Bitmap { size, format: Format::Bgra32, resolution: [1, 2, 3, 4], palette: None, locks: Locks::Free, pixels: Pixels::Guest(1) };
    objects.insert(Face::Bitmap, 100, Object::Bitmap(bitmap));
    objects.insert(Face::Clipper, 200, Object::Clipper(Some(Clipper { source: 100, rect: Rect { x: 0, y: 0, size: rect } })));
    objects.insert(Face::Turner, 300, Object::Turner(Turning::Ready(Turner { source: 200, kind: Kind::Clipper, turn: Turn::of_options(options) })));
    objects
}

proptest! {
    #[test]
    fn wrappers_answer_from_their_sources(width in 1u32..1000, height in 1u32..1000, options in 0u32..16) {
        let size = Size { width, height };
        let objects = chain(Size { width: 2000, height: 2000 }, size, options);
        let turn = Turn::of_options(options);
        let turned = facts(&objects, 300);
        prop_assert_eq!(turned.as_ref().map(|facts| facts.size), Ok(turn.size(size)));
        let resolution = if turn.swaps() { [3, 4, 1, 2] } else { [1, 2, 3, 4] };
        prop_assert_eq!(turned.map(|facts| facts.resolution), Ok(resolution));
        prop_assert!(locks(&objects, 100) && !locks(&objects, 200));
        prop_assert!(reads_guest(&objects, 100) && !reads_guest(&objects, 300));
        prop_assert_eq!(facts(&objects, 400), Err(Unread::Foreign));
    }

    #[test]
    fn copies_are_placed_inside_the_clip(width in 1u32..100, height in 1u32..100) {
        let size = Size { width, height };
        let objects = chain(Size { width: 200, height: 200 }, size, 0);
        let words = [0, 0, width.cast_signed(), height.cast_signed()];
        let whole = Rect { x: 0, y: 0, size };
        prop_assert_eq!(placed(&objects, 200, words), Ok(whole));
        let row = width.saturating_mul(4);
        let fitting = Buffer { stride: row, size: row.saturating_mul(height) };
        prop_assert_eq!(fitting.holds(Format::Bgra32, size), Ok(()));
        prop_assert_eq!(asked(&objects, 200, words, fitting), Ok(Some(whole)));
        let narrow = Buffer { stride: row.saturating_sub(1), size: fitting.size };
        prop_assert_eq!(asked(&objects, 200, words, narrow), Err(Unread::Refused(Refusal::InvalidArgument)));
    }

    #[test]
    fn only_frames_are_pictures(at in any::<u32>()) {
        let objects = chain(Size { width: 1, height: 1 }, Size { width: 1, height: 1 }, 0);
        prop_assert_eq!(framed(&objects, at).map(|_| ()), Err(Unread::Stranger));
        prop_assert_eq!(shot(&objects, at).map(|_| ()), Err(Unread::Stranger));
        prop_assert_eq!(streamed(&objects, at), None);
    }
}

#[test]
fn a_decoded_picture_tells_its_facts() {
    // 1x1 の 24 ビットの BMP。
    let mut data = b"BM".to_vec();
    for word in [58u32, 0, 54, 40, 1, 1, 0x0018_0001, 0, 4, 0, 0, 0, 0] {
        data.extend(word.to_le_bytes());
    }
    data.extend([1, 2, 3, 0]);
    let file = File::read(&data);
    let picture = file.as_ref().ok().and_then(|file| file.pictures.first());
    assert_eq!(picture.map(|picture| facts_of(picture).size), Some(Size { width: 1, height: 1 }));
}

proptest! {
    #[test]
    fn only_wic_objects_are_read_directly(at in 0_u32..3) {
        let mut objects = Objects::default();
        objects.insert(Face::Factory, 1, Object::Factory);
        prop_assert_eq!(guest_source(&objects, at), at == 2);
        prop_assert!(own_facts(&objects, at).is_err());
    }
}
