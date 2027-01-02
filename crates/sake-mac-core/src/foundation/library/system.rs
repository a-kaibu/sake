//! CoreFoundation の時計と辞書の関数と、Foundation のゾーンの関数。

use crate::objc::library::{Call, Code};

/// 時計、辞書、ゾーンの関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// `CFAbsoluteTimeGetCurrent`
    AbsoluteTime,
    /// `CFDictionaryGetValue`
    DictionaryValue,
    /// `NSDefaultMallocZone`
    DefaultZone,
    /// `NSCreateZone`
    CreateZone,
    /// `NSRecycleZone`
    RecycleZone,
}

/// 名前と関数の表 (番号の順)。
const FUNCTIONS: [(&[u8], System); 5] = [
    (b"_CFAbsoluteTimeGetCurrent", System::AbsoluteTime),
    (b"_CFDictionaryGetValue", System::DictionaryValue),
    (b"_NSDefaultMallocZone", System::DefaultZone),
    (b"_NSCreateZone", System::CreateZone),
    (b"_NSRecycleZone", System::RecycleZone),
];

impl System {
    /// 全て (番号の順)。
    pub fn every() -> impl Iterator<Item = System> {
        FUNCTIONS.into_iter().map(|(_, function)| function)
    }
}

/// 関数の呼び口を置いて、名前と番地を返す。
pub(super) fn functions(code: &mut Code) -> impl Iterator<Item = (&'static [u8], u64)> {
    FUNCTIONS.map(|(name, function)| (name, code.ask(Call::System(function)))).into_iter()
}
