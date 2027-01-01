//! ハンドルを閉じる処理の性質の試験。

use proptest::prelude::*;
use sake_host::FoldedPath;
use sake_kernel32_core::handles::{FileKey, Handles, Object};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Releasing, close_handle};
use crate::locking::tests::World;

impl Releasing for World {
    fn handles(&mut self) -> &mut Handles {
        &mut self.handles
    }

    fn close_file(&mut self, key: FileKey) -> Result<Option<FoldedPath>, Halt> {
        self.closed.push(key);
        Ok(None)
    }

    fn removed(&mut self, _: &FoldedPath) -> Result<(), Halt> {
        Ok(())
    }

    fn forget_async(&mut self, _: FileKey) -> Result<(), Halt> {
        Ok(())
    }

    fn release_object(&mut self, object: Object) -> Result<(), Halt> {
        self.released.push(object);
        Ok(())
    }
}

proptest! {
    /// 開いているハンドルは一度だけ閉じられ、指すものの放し方はファイルかどうかで分かれる。疑似ハンドルは何もしない。
    #[test]
    fn a_handle_closes_once(file in any::<bool>(), at in 0_usize..2) {
        let mut state = World::new();
        let object = if file { Object::File(state.keys[at]) } else { Object::Null };
        let handle = state.handles.insert(object).unwrap();
        prop_assert_eq!(close_handle(&mut state, (Handle(0xFFFF_FFFF),)), Ok(Answer::new(1)));
        prop_assert_eq!(close_handle(&mut state, (handle,)), Ok(Answer::new(1)));
        prop_assert_eq!(close_handle(&mut state, (handle,)), Ok(Answer::fail(WinError::INVALID_HANDLE, 0)));
        prop_assert_eq!(state.closed.len(), usize::from(file));
        prop_assert_eq!(state.released.len(), usize::from(!file));
    }
}
