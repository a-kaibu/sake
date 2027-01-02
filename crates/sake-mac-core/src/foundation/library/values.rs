//! `NSAttributedString`: 中身はホストが持つ。

use crate::objc::Methods;
use crate::objc::library::{Call, Code};

/// 中身を持つ値のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// `-initWithString:attributes:`
    InitAttributed,
    /// `-[NSAttributedString string]`
    AttributedString,
    /// `-[NSAttributedString length]`
    AttributedLength,
}

/// `NSAttributedString` のインスタンスメソッドの表。
pub(super) fn table(code: &mut Code) -> Methods {
    // mov r10, rcx (四つめの引数。syscall は RCX を壊す) ; ホストを呼ぶ
    let init = code.begin();
    code.put(&[0x49, 0x89, 0xCA]);
    code.host(Call::Value(Value::InitAttributed));
    code.put(&[0xC3]);
    let [string, length] = [Value::AttributedString, Value::AttributedLength].map(|value| code.ask(Call::Value(value)));
    vec![(b"initWithString:attributes:".to_vec(), init), (b"string".to_vec(), string), (b"length".to_vec(), length)]
}
