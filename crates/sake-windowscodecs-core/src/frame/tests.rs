use proptest::prelude::*;
use sake_image::{Rect, Size};

use super::*;
use crate::object::Face;
use crate::testing::decoding;

/// 絵のポインタ。
const FRAME: u32 = 0x100;

/// 中身 `bytes` の流れを持つ物。
struct Held {
    objects: Objects,
    bytes: Vec<u8>,
    at: u64,
}

impl Frames for Held {
    type Error = ();

    fn objects(&mut self) -> &mut Objects {
        &mut self.objects
    }

    fn spot(&mut self, _: Tap) -> Result<Spot<u64>, ()> {
        Ok(Spot::At(self.at))
    }

    fn place(&mut self, _: Tap, at: u64) -> Result<(), ()> {
        self.at = at;
        Ok(())
    }

    fn pull(&mut self, _: Tap, count: u32) -> Result<Vec<u8>, ()> {
        let from = usize::try_from(self.at).map_err(|_| ())?.min(self.bytes.len());
        let to = from.saturating_add(usize::try_from(count).map_err(|_| ())?).min(self.bytes.len());
        self.at = u64::try_from(to).map_err(|_| ())?;
        self.bytes.get(from..to).map(<[u8]>::to_vec).ok_or(())
    }

    fn cast_off(&mut self, _: Tap, _: u32) -> Result<(), ()> {
        Ok(())
    }

    fn resets_error(&mut self, _: Tap) -> Result<bool, ()> {
        Ok(false)
    }

    fn last_error(&mut self) -> Result<u32, ()> {
        Ok(0)
    }

    fn take_room(&mut self) -> Result<(), ()> {
        Ok(())
    }
}

fn held(tap: Tap) -> Held {
    let mut decoding = decoding();
    decoding.tap = tap;
    let bytes = decoding.data.to_vec();
    let mut objects = Objects::default();
    objects.insert(Face::Frame(0), FRAME, Object::Decoder(Box::new(decoding)));
    Held { objects, bytes, at: 0 }
}

/// 1 画素の矩形。
const ONE: Rect = Rect { x: 0, y: 0, size: Size { width: 1, height: 1 } };

proptest! {
    #[test]
    fn a_reread_leaves_the_stream_at_the_end_of_the_range(start in 0_u64..64, end in 0_u64..64) {
        let mut host = held(Tap::Inner(0));
        let len = u64::try_from(host.bytes.len()).unwrap();
        prop_assert_eq!(again(&mut host, FRAME, start..end), Ok(()));
        let from = start.min(len);
        prop_assert_eq!(host.at, end.min(len).max(from));
    }

    #[test]
    fn a_changed_stream_stops_the_copy(at in any::<prop::sample::Index>()) {
        let mut host = held(Tap::Inner(0));
        let index = at.index(host.bytes.len());
        if let Some(byte) = host.bytes.get_mut(index) {
            *byte = !*byte;
        }
        let copied = caught_up(&mut host, FRAME, (ONE, Shrink::Whole), (sake_image::Reads::Once, true));
        prop_assert_eq!(copied, Err(Stopped::Case(WindowscodecsCase::ChangedFile)));
    }

    #[test]
    fn a_game_stream_is_not_copied(address in any::<u32>()) {
        let mut host = held(Tap::Guest(address));
        let copied = rows(&mut host, FRAME, ONE, Shrink::Whole);
        prop_assert_eq!(copied, Err(Stopped::Case(WindowscodecsCase::ForeignStream)));
    }

    #[test]
    fn a_reached_picture_reads_nothing(counts in any::<bool>()) {
        let mut host = held(Tap::Inner(0));
        prop_assert_eq!(scanned(&mut host, FRAME, 1, counts), Ok(()));
        prop_assert_eq!(host.at, 0);
    }

    #[test]
    fn a_drawn_band_has_one_row_per_line(lines in 0_usize..8) {
        let host = held(Tap::Inner(0));
        let Some(Object::Decoder(decoding)) = host.objects.kind_ref(FRAME) else { return Err(TestCaseError::fail("デコーダー")) };
        let shot = picture(decoding, 0).ok_or_else(|| TestCaseError::fail("絵"))?;
        let seen = vec![0; lines];
        let drawn: Result<Rows, Stopped<()>> = drawn(shot, ONE, &seen);
        let row = row_len(shot.format, 1).unwrap();
        prop_assert_eq!(drawn.map(|rows| rows.bytes.len()), Ok(row.saturating_mul(lines)));
    }
}
