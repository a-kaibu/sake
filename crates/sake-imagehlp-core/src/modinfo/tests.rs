use proptest::prelude::*;
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::guest::Va;

use super::*;
use crate::addresses::tests::{Fake, ME, SIZE};
use crate::search::sym_initialize;
use sake_winapi::alloc::Blocks;

/// `IMAGEHLP_MODULE64` の大きさ。
const SIZE_OF: u32 = 1680;

impl Fake {
    /// ゲストに置いた NUL で終わる文字列。
    fn text(&mut self, text: &[u8]) -> Va {
        let at = self.heap.take(64, true).unwrap().unwrap();
        self.heap.guest().write(Va::new(at), text).unwrap();
        Va::new(at)
    }
}

fn load(state: &mut Fake, image: Va, base: u32) -> Answer {
    sym_load_module64(state, (ME, Handle(0), image, Va::new(0), LargeInteger(u64::from(base)), Capacity(0))).unwrap()
}

proptest! {
    /// 加えていないモジュールは引けず、加えれば一度だけ基底が返り、欄は像の値。
    #[test]
    fn a_module_is_added_once(invade in 0..2_u32, time in any::<u32>(), checksum in any::<u32>(), at in 0..SIZE) {
        let mut state = Fake::new(&[0x600], &[], 0);
        let base = state.base;
        state.heap.guest().write_words(Va::new(base.wrapping_add(0x48)), &[time]).unwrap();
        state.heap.guest().write_words(Va::new(base.wrapping_add(0x98)), &[checksum]).unwrap();
        let image = state.text(b"C:\\game\\game.exe\0");
        prop_assert_eq!(load(&mut state, image, base).error, Some(WinError::INVALID_HANDLE));
        sym_initialize(&mut state, (ME, Va::new(0), Flags(invade))).unwrap();
        let info = state.heap.take(SIZE_OF, true).unwrap().unwrap();
        state.heap.guest().write_words(Va::new(info), &[SIZE_OF]).unwrap();
        let address = LargeInteger(u64::from(base.wrapping_add(at)));
        let before = sym_get_module_info64(&mut state, (ME, address, Va::new(info))).unwrap();
        prop_assert_eq!(before.value, invade);
        let first = load(&mut state, image, base);
        prop_assert_eq!(first.value, if invade == 0 { base } else { 0 });
        prop_assert_eq!(load(&mut state, image, base).value, 0);
        prop_assert_eq!(sym_get_module_info64(&mut state, (ME, address, Va::new(info))).unwrap().value, 1);
        let words = state.heap.guest().words::<7>(Va::new(info.wrapping_add(8))).unwrap();
        prop_assert_eq!(words, [base, 0, SIZE, time, checksum, 1, 4]);
        let stamp = Loaded::at(&mut state.heap.guest(), base).unwrap().stamp(&mut state.heap.guest()).unwrap();
        prop_assert_eq!((stamp.1, stamp.2), (time, checksum));
    }

    /// 欄は位置ごとに別に置いた値で、大きさより後ろは書かない。
    #[test]
    fn the_record_holds_the_module(base in any::<u32>(), symbols in any::<u32>(), old in any::<bool>(), stem in "[a-z]{1,40}") {
        let size = if old { 1672 } else { SIZE_OF };
        let path = format!("C:\\a\\{stem}.dll");
        let module = Module { base, image_size: 1, time: 2, checksum: 3, symbols, machine: 0x8664, path: path.as_bytes() };
        let bytes = record(&module, size);
        prop_assert_eq!(bytes.len(), usize::try_from(size).unwrap());
        prop_assert_eq!(&bytes[8..12], &base.to_le_bytes()[..]);
        prop_assert_eq!(&bytes[28..32], &symbols.to_le_bytes()[..]);
        let kept = stem.len().min(31);
        let name: Vec<u8> = stem.bytes().take(kept).chain([0]).collect();
        prop_assert!(bytes.iter().skip(36).take(name.len()).eq(&name));
        prop_assert!(bytes.iter().skip(324).take(path.len()).eq(path.as_bytes()));
        if !old {
            prop_assert_eq!(&bytes[1672..1676], &0x8664_u32.to_le_bytes()[..]);
        }
    }
}
