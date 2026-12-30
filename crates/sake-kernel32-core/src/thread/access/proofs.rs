//! ハンドルの権利とスレッドのハンドルの指すもの (`granted`・`thread_object`) の性質。Windows 実機との照合は guest/procthr.c・
//! guest/waitmany.c の縦断試験。子のプロセスのスレッドを断る腕は `match` の網羅が守る (kome のプロセス ID は kome だけが作る)。

use sake_core::host::Stream;
use sake_winapi::error::WinError;

use super::{Held, granted, thread_object};
use crate::cases::Kernel32Case;
use crate::handles::{Object, ThreadRef};

/// 全ての権利の組で、求める権利のどれかを持つハンドルだけが使え、持たなければ ERROR_ACCESS_DENIED。
#[kani::proof]
#[kani::unwind(1)]
fn handle_rights() {
    let access: u32 = kani::any();
    let right: u32 = kani::any();
    let shift: u32 = kani::any();
    kani::assume(shift < 32);
    let result = granted(Held(access), right);
    if (access >> shift) & (right >> shift) & 1 == 1 {
        assert!(result == Ok(()));
    }
    assert!(result == Ok(()) || result == Err(WinError::ACCESS_DENIED));
    assert!(granted(Held(access), 0).is_err());
}

/// スレッドだけがその番号と権利で、他の DLL のものは測っていないとして断り、残りはスレッドでない。
#[kani::proof]
#[kani::unwind(6)]
fn thread_objects() {
    let id: u32 = kani::any();
    let thread = ThreadRef { id, access: kani::any() };
    assert_eq!(thread_object(Some(Object::Thread(thread))), Ok(Some(thread)));
    for other in [Object::Desktop, Object::Station] {
        assert_eq!(thread_object(Some(other)), Err(Kernel32Case::RegistryKeyHandle));
    }
    for own in [None, Some(Object::Null), Some(Object::ConsoleOutput(Stream::Out)), Some(Object::Process(id))] {
        assert_eq!(thread_object(own), Ok(None));
    }
}
