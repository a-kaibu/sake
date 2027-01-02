//! `NSNumber`: 値はホストが持つ。

use crate::objc::Methods;
use crate::objc::library::{Call, Code};

/// 値を作るときと読むときの型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `BOOL`
    Bool,
    /// `int`
    Int,
    /// `unsigned int`
    UnsignedInt,
    /// `NSInteger`
    Integer,
    /// `NSUInteger`
    UnsignedInteger,
    /// `long long`
    LongLong,
    /// `unsigned long long`
    UnsignedLongLong,
    /// `float`
    Float,
    /// `double`
    Double,
}

/// `NSNumber` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    /// `+numberWithBool:` など。
    Make(Kind),
    /// `-boolValue` など。
    Read(Kind),
    /// `-isEqual:`
    IsEqual,
    /// `-isEqualToNumber:`
    IsEqualToNumber,
    /// `-compare:`
    Compare,
    /// `-stringValue`
    StringValue,
    /// `-hash`
    Hash,
}

/// 型ごとの、作るメソッドと読むメソッドの名前。
const KINDS: [(Kind, &[u8], &[u8]); 9] = [
    (Kind::Bool, b"numberWithBool:", b"boolValue"),
    (Kind::Int, b"numberWithInt:", b"intValue"),
    (Kind::UnsignedInt, b"numberWithUnsignedInt:", b"unsignedIntValue"),
    (Kind::Integer, b"numberWithInteger:", b"integerValue"),
    (Kind::UnsignedInteger, b"numberWithUnsignedInteger:", b"unsignedIntegerValue"),
    (Kind::LongLong, b"numberWithLongLong:", b"longLongValue"),
    (Kind::UnsignedLongLong, b"numberWithUnsignedLongLong:", b"unsignedLongLongValue"),
    (Kind::Float, b"numberWithFloat:", b"floatValue"),
    (Kind::Double, b"numberWithDouble:", b"doubleValue"),
];

/// 作るのと読むの他のメソッドの名前。
const OTHERS: [(Number, &[u8]); 5] = [(Number::IsEqual, b"isEqual:"), (Number::IsEqualToNumber, b"isEqualToNumber:"), (Number::Compare, b"compare:"), (Number::StringValue, b"stringValue"), (Number::Hash, b"hash")];

impl Number {
    /// 全て (番号の順)。
    pub fn every() -> impl Iterator<Item = Number> {
        let kinds = KINDS.into_iter().flat_map(|(kind, ..)| [Self::Make(kind), Self::Read(kind)]);
        kinds.chain(OTHERS.into_iter().map(|(number, _)| number))
    }
}

/// `NSNumber` のインスタンスメソッドとクラスメソッドの表。引数は RDX か XMM0、答えは RAX か XMM0 のまま。
pub(super) fn tables(code: &mut Code) -> (Methods, Methods) {
    let mut instance = Methods::new();
    let mut class = Methods::new();
    for (kind, make, read) in KINDS {
        class.push((make.to_vec(), code.ask(Call::Number(Number::Make(kind)))));
        instance.push((read.to_vec(), code.ask(Call::Number(Number::Read(kind)))));
    }
    for (number, name) in OTHERS {
        instance.push((name.to_vec(), code.ask(Call::Number(number))));
    }
    (instance, class)
}
