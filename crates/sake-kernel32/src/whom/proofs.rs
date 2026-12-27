//! 相手のプロセスの選び方 (`target`)。Windows 実機との照合は guest/affinity.c・guest/termproc.c・guest/kernmisc.c の縦断試験。

use crate::whom::Right;
use crate::whom::Target;
use crate::whom::target;
use sake::host::Stream;
use sake::win::cases::Kernel32Case;
use sake::win::error::WinError;
use sake::win::handles::Object;
use sake::win::handles::ThreadRef;

/// プロセスでないものは、どの権利を求めても 6 か、他の DLL のものとして断る。
fn others(right: Right) {
    let value: u32 = kani::any();
    for other in [None, Some(Object::Null), Some(Object::ConsoleOutput(Stream::Out)), Some(Object::Thread(ThreadRef { id: value, access: value }))] {
        assert_eq!(target(other, right), Ok(Err(WinError::INVALID_HANDLE)));
    }
    for foreign in [Object::Desktop, Object::Station] {
        assert_eq!(target(Some(foreign), right), Err(Kernel32Case::RegistryKeyHandle));
    }
}

/// 0x400 のあるプロセスだけが問えて無ければ断り、0x200 のあるプロセスだけが変えられて無ければ 5。
#[kani::proof]
#[kani::unwind(6)]
fn queried_processes() {
    let access: u32 = kani::any();
    let expected = if access & 0x400 != 0 { Ok(Ok(Target::Own)) } else { Err(Kernel32Case::WithoutQueryInformation) };
    assert_eq!(target(Some(Object::Process(access)), Right::Query), expected);
    let expected = if access & 0x200 != 0 { Ok(Target::Own) } else { Err(WinError::ACCESS_DENIED) };
    assert_eq!(target(Some(Object::Process(access)), Right::Set), Ok(expected));
    others(if kani::any() { Right::Query } else { Right::Set });
}

/// 0x1 のあるプロセスだけが自分を終わらせ、無ければ 5。
#[kani::proof]
#[kani::unwind(6)]
fn terminated_processes() {
    let access: u32 = kani::any();
    let expected = if access & 1 != 0 { Ok(Target::Own) } else { Err(WinError::ACCESS_DENIED) };
    assert_eq!(target(Some(Object::Process(access)), Right::Terminate), Ok(expected));
    others(Right::Terminate);
}
