//! マスクを問えるハンドルの見分け (`queried`) の性質。Windows 実機との照合は guest/affinity.c の縦断試験。

use super::{Kernel32Case, Object, queried};
use crate::host::Stream;

/// 0x400 の権利のあるプロセスだけが問え、権利の無いプロセスと他の DLL のものは断り、残りはプロセスでない。
#[kani::proof]
#[kani::unwind(6)]
fn queried_processes() {
    let value: u32 = kani::any();
    let expected = if value & 0x400 != 0 { Ok(true) } else { Err(Kernel32Case::WithoutQueryInformation) };
    assert_eq!(queried(Some(Object::Process(value))), expected);
    for other in [Object::Desktop, Object::Station] {
        assert_eq!(queried(Some(other)), Err(Kernel32Case::RegistryKeyHandle));
    }
    for own in [None, Some(Object::ConsoleInput), Some(Object::ConsoleOutput(Stream::Out)), Some(Object::Thread(value))] {
        assert_eq!(queried(own), Ok(false));
    }
}
