use proptest::prelude::*;
use sake_image::{Format, Rect, Size};
use sake_ordered::BTreeMap;

use super::*;
use crate::foreign::Lazy;
use crate::object::Face;
use crate::source::Objects;
use crate::testing::holding;

const THIS: u32 = 0x10;
const SOURCE: u32 = 0x30;
const BLOCK: u32 = 0x4000;
const MADE: u32 = 0x5000;
const OUT: u32 = 0x6000;
const RECT: u32 = 0x7000;
const WHOLE: Size = Size { width: 4, height: 2 };

fn placed(pixels: Pixels, locks: Locks) -> Objects {
    let mut objects = Objects::default();
    let bitmap = Bitmap { size: WHOLE, format: Format::Bgra32, resolution: [0; 4], palette: None, locks, pixels };
    objects.insert(Face::Bitmap, THIS, Object::Bitmap(bitmap));
    objects
}

/// 作った据え付けの物と、重ねた後の据え付けと、答え。
fn run(objects: &mut Objects, memory: &mut BTreeMap<u32, u8>, rect: u32, flags: u32) -> (Option<Lock>, Locks, u32) {
    let mut step = LockBitmap::start(holding(objects, memory), (ComObject(THIS), Va::new(rect), Flags(flags), sake_winapi::portable::WordOut::narrow(Va::new(OUT))));
    let mut made = None;
    loop {
        let (wanted, next) = match step {
            Ok(Step::Ask(wanted, next)) => (wanted, next),
            Ok(Step::Done(answer)) => {
                let Some(Object::Bitmap(bitmap)) = objects.kind_ref(THIS) else { panic!("ビットマップが無い") };
                return (made, bitmap.locks, answer.value);
            }
            Err(halt) => panic!("止まった: {halt:?}"),
        };
        let supplied = match wanted {
            Wanted::Notice => Supplied::Done,
            Wanted::Copy { .. } => Supplied::Block(Held { at: BLOCK, stride: 16 }),
            Wanted::Object(object) => {
                if let Object::Lock(lock) = *object {
                    made = Some(lock);
                }
                Supplied::Made(MADE)
            }
            other @ (Wanted::Fill { .. } | Wanted::Load { .. } | Wanted::Placed { .. } | Wanted::Call(_) | Wanted::Return { .. }) => panic!("知らない頼み: {other:?}"),
        };
        step = LockBitmap::resume(holding(objects, memory), next, supplied);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_lock_points_into_or_copies_the_bitmap(x in 0_u32..4, y in 0_u32..2, flags in 1_u32..4, held in any::<bool>()) {
        let pixels = if held { Pixels::Held(Held { at: 0x100, stride: 16 }) } else { Pixels::View(SOURCE) };
        let mut objects = placed(pixels, Locks::Free);
        let words = [x, y, 4_u32.wrapping_sub(x), 2_u32.wrapping_sub(y)];
        let mut memory: BTreeMap<u32, u8> = (RECT..).zip(words.iter().flat_map(|word| word.to_le_bytes())).collect();
        for at in OUT..OUT.wrapping_add(4) {
            memory.insert(at, 0);
        }
        let (made, locks, value) = run(&mut objects, &mut memory, RECT, flags);
        prop_assert_eq!(value, 0);
        prop_assert_ne!(locks, Locks::Free);
        let lock = made.expect("据え付けの物が無い");
        prop_assert_eq!(lock.size, Size { width: words[2], height: words[3] });
        let rect = Rect { x, y, size: lock.size };
        let (at, place) = if held {
            (0x100_u32.wrapping_add(y.wrapping_mul(16)).wrapping_add(x.wrapping_mul(4)), Place::Inside)
        } else {
            (BLOCK, if flags & 2 == 0 { Place::Copy } else { Place::Back(rect) })
        };
        prop_assert_eq!((lock.at, lock.place), (at, place));
        let out: Vec<u8> = (OUT..OUT.wrapping_add(4)).map(|at| memory.get(&at).copied().unwrap_or_default()).collect();
        prop_assert_eq!(out, MADE.to_le_bytes().to_vec());
    }

    #[test]
    fn a_writer_keeps_others_out(flags in 1_u32..4) {
        let mut objects = placed(Pixels::Held(Held { at: 0x100, stride: 16 }), Locks::Exclusive);
        let mut memory = BTreeMap::new();
        let (made, locks, value) = run(&mut objects, &mut memory, 0, flags);
        prop_assert!(made.is_none());
        prop_assert_eq!(locks, Locks::Exclusive);
        prop_assert_eq!(value, code(Refusal::AlreadyLocked));
    }

    #[test]
    fn an_unfilled_bitmap_asks_for_its_source_before_locking(flags in any::<u32>()) {
        let mut objects = Objects::default();
        objects.insert(Face::Bitmap, THIS, Object::GuestBitmap(Lazy { source: SOURCE }));
        let mut memory = BTreeMap::new();
        let started = LockBitmap::start(holding(&mut objects, &mut memory), (ComObject(THIS), Va::new(0), Flags(flags), sake_winapi::portable::WordOut::narrow(Va::new(OUT))));
        let asked = match started {
            Ok(Step::Ask(Wanted::Fill { this, source, out, .. }, _)) => Some((this, source, out)),
            _ => None,
        };
        prop_assert_eq!(asked, Some((THIS, SOURCE, sake_winapi::portable::WordOut::narrow(Va::new(OUT)))));
    }
}
