//! 終わる子のプロセスのハンドルの数え方の Kani の検証。

use sake_advapi32_core::token::{Kind, Rights};
use super::exit::exit_count;
use crate::win::kernel32::mapping::{SectionKey, SectionRights};
use crate::win::kernel32::objects::Shared;
use crate::win::handles::{Object, ThreadRef};

/// 写像のハンドルは名前空間の項目で数え、自分のプロセス・トークン・スレッド・コンソールのハンドルは数えない。
#[kani::proof]
#[kani::unwind(1)]
fn procs_exit_count() {
    let word: u32 = kani::any();
    assert!(matches!(exit_count(&Object::Process(word)), None));
    assert!(matches!(exit_count(&Object::Token(Rights::granted(word), Kind::Primary)), None));
    assert!(matches!(exit_count(&Object::Thread(ThreadRef { id: word, access: word })), None));
    assert!(matches!(exit_count(&Object::Null), None));
    let key = SectionKey::new(word);
    assert!(exit_count(&Object::Section(key, SectionRights::All)) == Some(Shared::Section(key)));
}
