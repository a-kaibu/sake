//! スレッドの関数に渡されたハンドルの指す先 (`thread_of`) の性質。Windows 実機との照合は guest/suspended.c・semaphore.c の縦断試験。
//! 子のプロセスのスレッドを断る腕は、規則 child-handles と `match` の網羅が守る (kome のプロセス ID は kome だけが作る)。

use super::thread_of;
use crate::win::handles::Object;

/// スレッドのハンドルだけがその番号を答え、コンソール・自分のプロセス・トークンは番号を持たない。任意の番号と権利。
#[kani::proof]
#[kani::unwind(4)]
fn priority_thread_of() {
    let word: u32 = kani::any();
    assert!(matches!(thread_of(&Object::Thread(word)), Ok(Some(id)) if id == word));
    for object in [Object::ConsoleInput, Object::Process(word), Object::Token(word)] {
        assert!(matches!(thread_of(&object), Ok(None)));
    }
}
