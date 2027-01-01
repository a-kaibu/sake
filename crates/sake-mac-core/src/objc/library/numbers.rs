//! ホストの呼び出しの番号の順。

use super::{Call, Named, Returns};
use crate::appkit::library::Method;
use crate::foundation::library::{Info, Text, Value};

/// 番号の順。
pub(super) const CALLS: [Call; 42] = [
    Call::Send(Returns::Registers),
    Call::SendSuper(Returns::Registers),
    Call::Send(Returns::Memory),
    Call::SendSuper(Returns::Memory),
    Call::SendNamed(Named::Alloc),
    Call::SendNamed(Named::Init),
    Call::SendNamed(Named::New),
    Call::SendNamed(Named::Retain),
    Call::SendNamed(Named::Release),
    Call::SendNamed(Named::Autorelease),
    Call::Allocate,
    Call::ClassOf,
    Call::Retain,
    Call::Release,
    Call::Autorelease,
    Call::NextDestructor,
    Call::Free,
    Call::PoolPush,
    Call::PoolNext,
    Call::ReturnAutoreleased,
    Call::RetainReturned,
    Call::ClaimReturned,
    Call::Text(Text::Length),
    Call::Text(Text::CharacterAtIndex),
    Call::Text(Text::Utf8String),
    Call::Text(Text::UppercaseString),
    Call::Text(Text::LowercaseString),
    Call::Text(Text::StringByAppendingString),
    Call::Text(Text::IsEqualToString),
    Call::Text(Text::StringWithUtf8String),
    Call::Text(Text::StringWithFormat),
    Call::BlockField,
    Call::RetainCount,
    Call::Info(Info::Log),
    Call::Info(Info::ProcessInfo),
    Call::Info(Info::ProcessName),
    Call::Info(Info::MainBundle),
    Call::Info(Info::Localized),
    Call::Value(Value::DictionaryWithObject),
    Call::Value(Value::InitAttributed),
    Call::Value(Value::AttributedString),
    Call::Value(Value::AttributedLength),
];

/// 全ての呼び出し (番号の順): libobjc と Foundation の後に AppKit。
pub(super) fn every() -> impl Iterator<Item = Call> {
    CALLS.into_iter().chain(Method::ALL.into_iter().map(Call::App))
}
