//! `NSString` の部分と写しと、`NSMutableString`。文字はホストが持つ。

use crate::objc::Methods;
use crate::objc::library::{Call, Code};

/// 文字列を作る・切り出す・書き換えるメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Editing {
    /// `+string` と `+stringWithCapacity:`
    New,
    /// `+stringWithString:`
    WithString,
    /// `-init` と `-initWithCapacity:`
    Init,
    /// `-initWithString:`
    InitWithString,
    /// `-copy`
    Copy,
    /// `-mutableCopy`
    MutableCopy,
    /// `-substringWithRange:`
    Substring,
    /// `-substringFromIndex:`
    From,
    /// `-substringToIndex:`
    To,
    /// `-rangeOfString:`
    Find,
    /// `-rangeOfString:options:`
    FindWith,
    /// `-stringByAppendingPathComponent:`
    AppendPath,
    /// `-appendString:`
    Append,
    /// `-appendFormat:`
    AppendFormat,
    /// `-setString:`
    Set,
    /// `-insertString:atIndex:`
    Insert,
    /// `-deleteCharactersInRange:`
    Delete,
    /// `-replaceCharactersInRange:withString:`
    Replace,
    /// `-replaceOccurrencesOfString:withString:options:range:`
    ReplaceAll,
}

/// メソッドの名前と、することと、載る表。
const METHODS: [(&[u8], Editing, Table); 23] = [
    (b"string", Editing::New, Table::Class),
    (b"stringWithCapacity:", Editing::New, Table::Class),
    (b"stringWithString:", Editing::WithString, Table::Class),
    (b"init", Editing::Init, Table::Instance),
    (b"initWithCapacity:", Editing::Init, Table::Instance),
    (b"initWithString:", Editing::InitWithString, Table::Instance),
    (b"copy", Editing::Copy, Table::Instance),
    (b"mutableCopy", Editing::MutableCopy, Table::Instance),
    // (zone は使わない)
    (b"copyWithZone:", Editing::Copy, Table::Instance),
    (b"mutableCopyWithZone:", Editing::MutableCopy, Table::Instance),
    (b"substringWithRange:", Editing::Substring, Table::Instance),
    (b"substringFromIndex:", Editing::From, Table::Instance),
    (b"substringToIndex:", Editing::To, Table::Instance),
    (b"rangeOfString:", Editing::Find, Table::Instance),
    (b"rangeOfString:options:", Editing::FindWith, Table::Instance),
    (b"stringByAppendingPathComponent:", Editing::AppendPath, Table::Instance),
    (b"appendString:", Editing::Append, Table::Mutable),
    (b"appendFormat:", Editing::AppendFormat, Table::Mutable),
    (b"setString:", Editing::Set, Table::Mutable),
    (b"insertString:atIndex:", Editing::Insert, Table::Mutable),
    (b"deleteCharactersInRange:", Editing::Delete, Table::Mutable),
    (b"replaceCharactersInRange:withString:", Editing::Replace, Table::Mutable),
    (b"replaceOccurrencesOfString:withString:options:range:", Editing::ReplaceAll, Table::Mutable),
];

/// 呼び出し (番号の順)。
const EVERY: [Editing; 19] = [
    Editing::New, Editing::WithString, Editing::Init, Editing::InitWithString, Editing::Copy, Editing::MutableCopy, Editing::Substring,
    Editing::From, Editing::To, Editing::Find, Editing::FindWith, Editing::AppendPath, Editing::Append, Editing::AppendFormat,
    Editing::Set, Editing::Insert, Editing::Delete, Editing::Replace, Editing::ReplaceAll,
];

/// メソッドの載る表。`NSMutableString` は `NSString` のものを継ぐ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Table {
    /// `NSString` のインスタンスメソッド。
    Instance,
    /// `NSString` のクラスメソッド。
    Class,
    /// `NSMutableString` のインスタンスメソッド。
    Mutable,
}

impl Editing {
    /// 全て (番号の順)。
    pub fn every() -> impl Iterator<Item = Editing> {
        EVERY.into_iter()
    }
}

/// `NSString` と `NSMutableString` の表。
#[derive(Debug, Default)]
pub(super) struct Tables {
    pub(super) string: Methods,
    pub(super) string_class: Methods,
    pub(super) mutable: Methods,
}

/// ホストを呼んで戻る。4 番目の引数は R10 に移す (syscall は RCX を壊す)。
fn asking(code: &mut Code, editing: Editing) -> u64 {
    let at = code.begin();
    // mov r10, rcx
    code.put(&[0x49, 0x89, 0xCA]);
    code.host(Call::Editing(editing));
    code.put(&[0xC3]);
    at
}

/// 呼び口を置いて、表を返す。
pub(super) fn tables(code: &mut Code) -> Tables {
    let places = EVERY.map(|editing| (editing, asking(code, editing)));
    let mut tables = Tables::default();
    for (name, editing, table) in METHODS {
        let Some(at) = places.iter().find(|(known, _)| *known == editing).map(|(_, at)| *at) else { continue };
        let methods = match table {
            Table::Instance => &mut tables.string,
            Table::Class => &mut tables.string_class,
            Table::Mutable => &mut tables.mutable,
        };
        methods.push((name.to_vec(), at));
    }
    tables
}
