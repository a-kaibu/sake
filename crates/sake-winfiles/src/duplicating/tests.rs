//! ハンドルを写す処理の性質の試験。

use proptest::prelude::*;
use sake_kernel32_core::handles::Object;
use sake_winapi::args::{AccessMask, Bool32, Flags, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use super::{Duplicating, duplicate_handle};
use crate::locking::tests::World;

const OUT: u32 = 0x100;

impl Duplicating for World {
    fn current_thread(&self) -> Result<u32, Halt> {
        Ok(7)
    }

    fn another(&mut self, object: Object) -> Result<Option<Handle>, Halt> {
        Ok(self.handles.insert(object))
    }
}

proptest! {
    /// 写しは元と違う数値で同じものを指し、元を閉じる写しは同じ数値になる。開いていない元は無効。
    #[test]
    fn a_copy_names_the_same_object(close in any::<bool>(), inherit in any::<u32>()) {
        let mut state = World::new();
        let source = state.handles.insert(Object::File(state.keys[0])).unwrap();
        let flags = Flags(2 | u32::from(close));
        let args = |source| (Handle(0xFFFF_FFFF), source, Handle(0xFFFF_FFFF), HandleOut::narrow(Va::new(OUT)), AccessMask(0), Bool32(inherit), flags);
        prop_assert_eq!(duplicate_handle(&mut state, args(source)), Ok(Answer::new(1)));
        let mut bytes = [0; 4];
        crate::testing::load(&state.memory, Va::new(OUT), &mut bytes);
        let copy = Handle(u32::from_le_bytes(bytes));
        prop_assert_eq!(copy == source, close);
        prop_assert_eq!(state.handles.get(copy), state.handles.get(source).or(Some(Object::File(state.keys[0]))));
        prop_assert_eq!(duplicate_handle(&mut state, args(Handle(0x400))), Ok(Answer::fail(WinError::INVALID_HANDLE, 0)));
    }
}
