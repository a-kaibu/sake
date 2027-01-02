//! `NSIndexSet`・`NSLock`・`NSConditionLock`・`NSData`・`NSError` のクラスと、`NSString` の符号の変換。クラスの構造体は、頁の決まった物の後ろに並べる。

use sake_num::{Absent, OrAbsent as _};

use crate::objc::Definition;
use crate::objc::library::{Call, Code};

/// ホストの行うメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Added {
    /// `+indexSet`
    IndexSet,
    /// `+indexSetWithIndex:`
    IndexSetWithIndex,
    /// `+indexSetWithIndexesInRange:`
    IndexSetWithRange,
    /// `-count`
    Count,
    /// `-firstIndex`
    FirstIndex,
    /// `-lastIndex`
    LastIndex,
    /// `-containsIndex:`
    ContainsIndex,
    /// `-indexGreaterThanIndex:`
    IndexGreaterThan,
    /// `-indexLessThanIndex:`
    IndexLessThan,
    /// `-isEqual:`
    SameIndexes,
    /// `-hash`。同じ集合は同じ値。
    IndexHash,
    /// `-lock`
    Lock,
    /// `-tryLock`
    TryLock,
    /// `-unlock`
    Unlock,
    /// `-initWithCondition:`
    InitWithCondition,
    /// `-condition`
    Condition,
    /// `-lockWhenCondition:`
    LockWhen,
    /// `-tryLockWhenCondition:`
    TryLockWhen,
    /// `-unlockWithCondition:`
    UnlockWith,
    /// `+data`
    Data,
    /// `+dataWithBytes:length:`
    DataWithBytes,
    /// `+dataWithContentsOfFile:options:error:`
    DataWithFile,
    /// `+dataWithContentsOfFile:`
    DataWithPath,
    /// `-initWithData:` (`NSData`)
    InitData,
    /// `-length`
    Length,
    /// `-bytes`
    Bytes,
    /// `-getBytes:range:`
    GetBytes,
    /// `-isEqualToData:` と `-isEqual:`
    SameData,
    /// `-hash`。同じ中身は同じ値。
    DataHash,
    /// `-writeToFile:atomically:`
    WriteToFile,
    /// `-dataUsingEncoding:`
    Encode,
    /// `-initWithData:encoding:`
    DecodeData,
    /// `-initWithBytes:length:encoding:`
    DecodeBytes,
    /// `+errorWithDomain:code:userInfo:`
    Error,
    /// `-domain`
    Domain,
    /// `-code`
    Code,
    /// `-userInfo`
    UserInfo,
    /// `-localizedDescription`
    Description,
    /// `-isEqual:` (`NSError`)
    SameError,
    /// `-hash` (`NSError`。値は測っていないので止める)
    ErrorHash,
}

/// メソッドを置く表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Table {
    /// `NSIndexSet` のインスタンスメソッド。
    Indexes,
    /// `NSIndexSet` のクラスメソッド。
    IndexesClass,
    /// `NSLock` のインスタンスメソッド。
    Lock,
    /// `NSConditionLock` のインスタンスメソッド。
    ConditionLock,
    /// `NSData` のインスタンスメソッド。
    Data,
    /// `NSData` のクラスメソッド。
    DataClass,
    /// `NSError` のインスタンスメソッド。
    Error,
    /// `NSError` のクラスメソッド。
    ErrorClass,
    /// `NSString` のインスタンスメソッドに足すもの。
    Text,
}

/// 名前と、することと、置く表 (番号の順)。
const METHODS: [(&[u8], Added, Table); 44] = [
    (b"indexSet", Added::IndexSet, Table::IndexesClass),
    (b"indexSetWithIndex:", Added::IndexSetWithIndex, Table::IndexesClass),
    (b"indexSetWithIndexesInRange:", Added::IndexSetWithRange, Table::IndexesClass),
    (b"count", Added::Count, Table::Indexes),
    (b"firstIndex", Added::FirstIndex, Table::Indexes),
    (b"lastIndex", Added::LastIndex, Table::Indexes),
    (b"containsIndex:", Added::ContainsIndex, Table::Indexes),
    (b"indexGreaterThanIndex:", Added::IndexGreaterThan, Table::Indexes),
    (b"indexLessThanIndex:", Added::IndexLessThan, Table::Indexes),
    (b"isEqual:", Added::SameIndexes, Table::Indexes),
    (b"hash", Added::IndexHash, Table::Indexes),
    (b"lock", Added::Lock, Table::Lock),
    (b"tryLock", Added::TryLock, Table::Lock),
    (b"unlock", Added::Unlock, Table::Lock),
    (b"lock", Added::Lock, Table::ConditionLock),
    (b"tryLock", Added::TryLock, Table::ConditionLock),
    (b"unlock", Added::Unlock, Table::ConditionLock),
    (b"initWithCondition:", Added::InitWithCondition, Table::ConditionLock),
    (b"condition", Added::Condition, Table::ConditionLock),
    (b"lockWhenCondition:", Added::LockWhen, Table::ConditionLock),
    (b"tryLockWhenCondition:", Added::TryLockWhen, Table::ConditionLock),
    (b"unlockWithCondition:", Added::UnlockWith, Table::ConditionLock),
    (b"data", Added::Data, Table::DataClass),
    (b"dataWithBytes:length:", Added::DataWithBytes, Table::DataClass),
    (b"dataWithContentsOfFile:options:error:", Added::DataWithFile, Table::DataClass),
    (b"dataWithContentsOfFile:", Added::DataWithPath, Table::DataClass),
    (b"initWithData:", Added::InitData, Table::Data),
    (b"length", Added::Length, Table::Data),
    (b"bytes", Added::Bytes, Table::Data),
    (b"getBytes:range:", Added::GetBytes, Table::Data),
    (b"isEqualToData:", Added::SameData, Table::Data),
    (b"isEqual:", Added::SameData, Table::Data),
    (b"hash", Added::DataHash, Table::Data),
    (b"writeToFile:atomically:", Added::WriteToFile, Table::Data),
    (b"dataUsingEncoding:", Added::Encode, Table::Text),
    (b"initWithData:encoding:", Added::DecodeData, Table::Text),
    (b"initWithBytes:length:encoding:", Added::DecodeBytes, Table::Text),
    (b"errorWithDomain:code:userInfo:", Added::Error, Table::ErrorClass),
    (b"domain", Added::Domain, Table::Error),
    (b"code", Added::Code, Table::Error),
    (b"userInfo", Added::UserInfo, Table::Error),
    (b"localizedDescription", Added::Description, Table::Error),
    (b"isEqual:", Added::SameError, Table::Error),
    (b"hash", Added::ErrorHash, Table::Error),
];

impl Added {
    /// 全て (番号の順。二つのクラスに置くものは二度現れるが、番号は先のもの)。
    pub fn every() -> impl Iterator<Item = Added> {
        METHODS.into_iter().map(|(_, added, _)| added)
    }
}

/// クラスの名前と、クラスとメタクラスを置く名前。
const CLASSES: [(&[u8], &[u8], &[u8]); 5] = [
    (b"NSIndexSet", b"_OBJC_CLASS_$_NSIndexSet", b"_OBJC_METACLASS_$_NSIndexSet"),
    (b"NSLock", b"_OBJC_CLASS_$_NSLock", b"_OBJC_METACLASS_$_NSLock"),
    (b"NSConditionLock", b"_OBJC_CLASS_$_NSConditionLock", b"_OBJC_METACLASS_$_NSConditionLock"),
    (b"NSData", b"_OBJC_CLASS_$_NSData", b"_OBJC_METACLASS_$_NSData"),
    (b"NSError", b"_OBJC_CLASS_$_NSError", b"_OBJC_METACLASS_$_NSError"),
];

/// クラスを置く所と、上のクラスとその isa、空のキャッシュ。
pub(super) struct Place {
    /// 五つのクラスの構造体を置き始める番地。
    pub(super) at: u64,
    /// `NSObject`。
    pub(super) object: u64,
    /// `NSString` のメタクラス (クラスメソッドの探し先は表で決めるので、どのメタクラスもこれを isa にする)。
    pub(super) meta: u64,
    /// 空のキャッシュ。
    pub(super) cache: u64,
}

/// クラスと、データの頁に足す中身と、取り込める名前。
pub(super) struct Classes {
    pub(super) classes: [Definition; 5],
    /// `NSString` に足すメソッド。
    pub(super) text: Vec<(Vec<u8>, u64)>,
    pub(super) data: Vec<u8>,
    pub(super) symbols: Vec<(&'static [u8], u64)>,
}

/// クラスの構造体の大きさ。
const STRUCT: u64 = 40;

/// `place` に置くクラス。
pub(super) fn classes(code: &mut Code, place: &Place) -> Classes {
    // mov r10, rcx (四つめの引数 (`NSRange` の長さ)。syscall は RCX を壊す) ; ホストを呼ぶ
    let methods = METHODS.map(|(name, added, table)| {
        let at = code.begin();
        code.put(&[0x49, 0x89, 0xCA]);
        code.host(Call::Added(added));
        code.put(&[0xC3]);
        (name, at, table)
    });
    let of = |wanted: Table| {
        let mut found = Vec::new();
        for (name, at, table) in &methods {
            if *table == wanted {
                found.push((name.to_vec(), *at));
            }
        }
        found
    };
    let tables = [(of(Table::Indexes), of(Table::IndexesClass)), (of(Table::Lock), Vec::new()), (of(Table::ConditionLock), Vec::new()), (of(Table::Data), of(Table::DataClass)), (of(Table::Error), of(Table::ErrorClass))];
    let text = of(Table::Text);
    let mut data = Vec::new();
    let mut symbols = Vec::new();
    let mut at = place.at;
    let mut tables = tables.into_iter();
    let classes = CLASSES.map(|(name, symbol, meta_symbol)| {
        // (`CLASSES` と `tables` はどちらも五つ)
        let (methods, class_methods) = tables.next().absent(Absent::PastEnd, (Vec::new(), Vec::new()));
        let meta = at.wrapping_add(STRUCT);
        for word in [meta, 0, place.cache, 0, 0, place.meta, 0, place.cache, 0, 0] {
            data.extend_from_slice(&word.to_le_bytes());
        }
        symbols.extend([(symbol, at), (meta_symbol, meta)]);
        let class = Definition { at, meta, superclass: Some(place.object), name: name.to_vec(), instance_start: 8, instance_size: 8, methods, class_methods, ivars: Vec::new() };
        at = meta.wrapping_add(STRUCT);
        class
    });
    Classes { classes, text, data, symbols }
}
