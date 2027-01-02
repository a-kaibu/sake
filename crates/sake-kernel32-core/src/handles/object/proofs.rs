//! 名前空間に数えるハンドルの Kani の検証。

use super::{Object, ThreadRef, token};
use crate::handles::keys::SectionRights;
use crate::sync::SectionKey;
use crate::sync::Shared;

/// 写像のハンドルは名前空間の項目で数え、自分のプロセス・トークン・スレッド・コンソールのハンドルは数えない。
#[kani::proof]
#[kani::unwind(1)]
fn objects_counted() {
    let word: u32 = kani::any();
    assert!(matches!(Object::Process(word).counted(), None));
    assert!(matches!(Object::Token(token::Rights::granted(word), token::Kind::Primary).counted(), None));
    assert!(matches!(Object::Thread(ThreadRef { id: word, access: word }).counted(), None));
    assert!(matches!(Object::Null.counted(), None));
    let key = SectionKey::new(word);
    assert!(Object::Section(key, SectionRights::All).counted() == Some(Shared::Section(key)));
}
