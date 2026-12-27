//! 自前の Foundation と CoreFoundation: `NSString` のクラスと、そのメソッドの機械語。
//!
//! libobjc と同じく、一枚のコードの頁と次の一枚のデータの頁に置く。メソッドの機械語はホストを呼んで戻るだけで、文字の並びは
//! ホストが持つ。定数の文字列 (`__cfstring`) の `isa` は、取り込んだ `___CFConstantStringClassReference` (定数の文字列の
//! クラス) になる。

use crate::libsystem::PAGE;
pub use crate::objc::library::Root;
use crate::objc::library::{named, Call, Code};
use crate::objc::{Definition, Methods};

/// Foundation の場所。
pub const FOUNDATION: &[u8] = b"/System/Library/Frameworks/Foundation.framework/Versions/C/Foundation";
/// CoreFoundation の場所。
pub const COREFOUNDATION: &[u8] = b"/System/Library/Frameworks/CoreFoundation.framework/Versions/A/CoreFoundation";

/// `NSString` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// `length`
    Length,
    /// `characterAtIndex:`
    CharacterAtIndex,
    /// `UTF8String`
    Utf8String,
    /// `uppercaseString`
    UppercaseString,
    /// `lowercaseString`
    LowercaseString,
    /// `stringByAppendingString:`
    StringByAppendingString,
    /// `isEqualToString:` と `isEqual:`
    IsEqualToString,
    /// `+stringWithUTF8String:`
    StringWithUtf8String,
    /// `+stringWithFormat:`
    StringWithFormat,
}

/// インスタンスメソッドの名前と、することの表。
const METHODS: [(&[u8], Text); 8] = [
    (b"length", Text::Length),
    (b"characterAtIndex:", Text::CharacterAtIndex),
    (b"UTF8String", Text::Utf8String),
    (b"uppercaseString", Text::UppercaseString),
    (b"lowercaseString", Text::LowercaseString),
    (b"stringByAppendingString:", Text::StringByAppendingString),
    (b"isEqualToString:", Text::IsEqualToString),
    (b"isEqual:", Text::IsEqualToString),
];

/// クラスの構造体の大きさ。
const STRUCT: usize = 40;
/// データの頁の中の、クラスとメタクラスと空のキャッシュの位置。
const STRING: usize = 0;
const STRING_META: usize = STRING + STRUCT;
const CONSTANT: usize = STRING_META + STRUCT;
const CONSTANT_META: usize = CONSTANT + STRUCT;
const CACHE: usize = CONSTANT_META + STRUCT;
const END: usize = CACHE + 16;

/// Foundation の頁の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Framework {
    /// コードの頁のバイト列。
    pub code: Vec<u8>,
    /// データの頁のバイト列。
    pub data: Vec<u8>,
    /// 取り込める名前と、番地。
    pub symbols: Vec<(&'static [u8], u64)>,
    /// 登録するクラス (`NSString` と定数の文字列のクラス)。
    pub classes: [Definition; 2],
}

impl Framework {
    /// `name` の番地。
    ///
    /// # 契約
    /// - 後: この頁にある名前なら番地 @test(sake-mac-core foundation::library::tests::every_name_has_its_place)
    ///
    /// 篩型で絞らない: どの名前でも (無ければ None)
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<u64> {
        named(&self.symbols, name)
    }
}

/// `base` に置く Foundation。`object` は libobjc の `NSObject` のクラス。
///
/// # 契約
/// - 後: 取り込める名前と、`NSObject` の下の `NSString` と定数の文字列のクラス @test(sake-mac-core foundation::library::tests::every_name_has_its_place)
///
/// 篩型で絞らない: どの番地でも (番地は 2^64 で回る)
#[must_use]
pub fn framework(base: u64, object: Root) -> Framework {
    let mut code = Code { bytes: Vec::new(), base };
    let place = |offset: usize| base.wrapping_add(sake_num::len64(PAGE)).wrapping_add(sake_num::len64(offset));
    let mut methods = Methods::new();
    for (name, text) in METHODS {
        methods.push((name.to_vec(), code.ask(Call::Text(text))));
    }
    let made = code.ask(Call::Text(Text::StringWithUtf8String));
    // mov r10, rcx (可変長引数の一つめ。syscall は RCX を壊す) ; ホストを呼ぶ
    let formatted = code.begin();
    code.put(&[0x49, 0x89, 0xCA]);
    code.host(Call::Text(Text::StringWithFormat));
    code.put(&[0xC3]);
    let mut data = Vec::new();
    // クラス: isa はメタクラス。上のクラスは表 (`classes`) で決めるので、ここでは 0
    for meta in [place(STRING_META), place(STRING_META), place(CONSTANT_META), place(STRING_META)] {
        for word in [meta, 0, place(CACHE), 0, 0] {
            data.extend_from_slice(&word.to_le_bytes());
        }
    }
    data.resize(END, 0);
    let string = Definition {
        at: place(STRING),
        meta: place(STRING_META),
        superclass: Some(object.0),
        name: b"NSString".to_vec(),
        instance_start: 8,
        instance_size: 8,
        methods,
        class_methods: vec![(b"stringWithUTF8String:".to_vec(), made), (b"stringWithFormat:".to_vec(), formatted)],
        ivars: Vec::new(),
    };
    let constant = Definition { at: place(CONSTANT), meta: place(CONSTANT_META), superclass: Some(place(STRING)), name: b"__NSCFConstantString".to_vec(), instance_start: 8, instance_size: 32, ..Definition::default() };
    let symbols: Vec<(&'static [u8], u64)> = vec![
        (b"_OBJC_CLASS_$_NSString", place(STRING)),
        (b"_OBJC_METACLASS_$_NSString", place(STRING_META)),
        (b"___CFConstantStringClassReference", place(CONSTANT)),
    ];
    Framework { code: code.bytes, data, symbols, classes: [string, constant] }
}

#[cfg(test)]
mod tests;
