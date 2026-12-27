//! 待てないハンドルの答えの性質。Windows 実機との照合は guest/waittimer.c の縦断試験。

use sake_advapi32_core::token::{Kind, Rights};
use super::refused;
use crate::win::cases::Kernel32Case;
use crate::win::handles::{Object, ThreadRef};

/// 自分のプロセス・トークン・コンソールのハンドルは、どの権利でも待ちを扱わない使い方になる。
#[kani::proof]
#[kani::unwind(1)]
fn wait_refused_handles() {
    let access: u32 = kani::any();
    assert!(matches!(refused(&Object::Token(Rights::granted(access), Kind::Primary)), Some(Kernel32Case::WaitToken)));
    assert!(refused(&Object::Process(access)).is_none());
    assert!(matches!(refused(&Object::Null), Some(Kernel32Case::WaitFileOrConsole)));
    let id: u32 = kani::any();
    assert!(refused(&Object::Thread(ThreadRef { id, access: kani::any() })).is_none());
}
