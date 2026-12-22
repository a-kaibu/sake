//! 終わる子のプロセスのハンドルの数え方の Kani の検証。

use super::exit_count;
use crate::win::cases::Kernel32Case;
use crate::win::handles::{Object, ThreadRef};

/// 写像のハンドルは拒み、自分のプロセス・トークン・スレッド・コンソールのハンドルは数えない。
#[kani::proof]
#[kani::unwind(1)]
fn procs_exit_count() {
    let word: u32 = kani::any();
    assert!(matches!(exit_count(&Object::Process(word)), Ok(None)));
    assert!(matches!(exit_count(&Object::Token(word)), Ok(None)));
    assert!(matches!(exit_count(&Object::Thread(ThreadRef { id: word, access: word })), Ok(None)));
    assert!(matches!(exit_count(&Object::ConsoleInput), Ok(None)));
    let section = Object::Section(crate::win::kernel32::mapping::SectionKey::proof(word), crate::win::kernel32::mapping::SectionRights::All);
    assert!(matches!(exit_count(&section), Err(Kernel32Case::ExitWithMapping)));
}
