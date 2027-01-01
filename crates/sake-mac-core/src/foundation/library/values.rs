//! `NSDictionary` と `NSAttributedString`: 中身はホストが持つ。

use crate::objc::Methods;
use crate::objc::library::{Call, Code};

/// 中身を持つ値のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// `+dictionaryWithObject:forKey:`
    DictionaryWithObject,
    /// `-initWithString:attributes:`
    InitAttributed,
    /// `-[NSAttributedString string]`
    AttributedString,
    /// `-[NSAttributedString length]`
    AttributedLength,
}

/// メソッドの表。始めは `NSDictionary` のクラスメソッド、次は `NSAttributedString` のインスタンスメソッド。
pub(super) fn tables(code: &mut Code) -> [Methods; 2] {
    // mov r10, rcx (四つめの引数。syscall は RCX を壊す) ; ホストを呼ぶ
    let mut fourth = |value| {
        let at = code.begin();
        code.put(&[0x49, 0x89, 0xCA]);
        code.host(Call::Value(value));
        code.put(&[0xC3]);
        at
    };
    let [with_object, init] = [Value::DictionaryWithObject, Value::InitAttributed].map(&mut fourth);
    let [string, length] = [Value::AttributedString, Value::AttributedLength].map(|value| code.ask(Call::Value(value)));
    [
        vec![(b"dictionaryWithObject:forKey:".to_vec(), with_object)],
        vec![(b"initWithString:attributes:".to_vec(), init), (b"string".to_vec(), string), (b"length".to_vec(), length)],
    ]
}
