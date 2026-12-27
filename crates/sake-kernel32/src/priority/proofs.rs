//! ハンドルの指すもののスレッドの番号 (`thread_object`) と、譲った答え (`switched`) の性質。Windows 実機との照合は guest/waitmany.c・
//! guest/suspended.c・guest/headless.c の縦断試験。
//! 子のプロセスのスレッドを断る腕は、規則 child-handles と `match` の網羅が守る (kome のプロセス ID は kome だけが作る)。

use sake::win::kernel32::priority::Kernel32Case;
use sake::win::kernel32::priority::Object;
use sake::win::kernel32::priority::ThreadRef;
use crate::priority::switched;
use crate::priority::thread_object;
use sake::host::Stream;

/// 全ての数で、答えは TRUE か FALSE で、実行待ちがあるときだけ TRUE。
#[kani::proof]
#[kani::unwind(1)]
fn switch_answers() {
    let ready: usize = kani::any();
    let answer = switched(ready);
    assert!(answer <= 1 && (answer == 0) == (ready == 0));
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
