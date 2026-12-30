//! WIC のビットマップの方法の呼び出し。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Argument, Invoke, Slot};
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::Call;

/// WICBitmapLockRead と WICBitmapLockWrite。
const LOCK_BOTH: u32 = 3;

/// 呼び出し `call` をゲストの関数の呼び出しにする。
pub(crate) fn invoke(guest: &mut Guest<'_>, call: Call) -> Result<Invoke, Halt> {
    let out = || Argument::Block(vec![0; 4]);
    let (object, slot, rest) = match call {
        Call::AddRef(object) => (object, Slot::ADD_REF, Vec::new()),
        Call::Release(object) => (object, Slot::RELEASE, Vec::new()),
        Call::Size(source) => (source, Slot(3), vec![out(), out()]),
        Call::Format(source) => (source, Slot(4), vec![Argument::Block(vec![0; 16])]),
        Call::Lock { bitmap, size: [width, height] } => {
            let whole = [0, 0, width, height].iter().flat_map(|word: &u32| word.to_le_bytes()).collect();
            (bitmap, Slot(8), vec![Argument::Block(whole), Argument::Value(LOCK_BOTH), out()])
        }
        Call::Data(lock) => (lock, Slot(5), vec![out(), out()]),
        Call::Stride(lock) => (lock, Slot(4), vec![out()]),
    };
    Invoke::method(guest, (ComObject(object), Word::Narrow), slot, rest)
}
