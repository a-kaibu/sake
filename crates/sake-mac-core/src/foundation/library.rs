//! 自前の Foundation と CoreFoundation: `NSString` のクラスと、そのメソッドの機械語。
//!
//! libobjc と同じく、一枚のコードの頁と次の一枚のデータの頁に置く。メソッドの機械語はホストを呼んで戻るだけで、文字の並びは
//! ホストが持つ。定数の文字列 (`__cfstring`) の `isa` は、取り込んだ `___CFConstantStringClassReference` (定数の文字列の
//! クラス) になる。

use crate::libsystem::PAGE;
mod pool;
mod values;

pub use pool::Pools;
pub use values::Value;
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

/// `NSLog` と、`NSProcessInfo`・`NSBundle` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Info {
    /// `NSLog`
    Log,
    /// `+processInfo`
    ProcessInfo,
    /// `-processName`
    ProcessName,
    /// `+mainBundle`
    MainBundle,
    /// `-localizedStringForKey:value:table:`
    Localized,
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
const PROCESS: usize = CONSTANT_META + STRUCT;
const PROCESS_META: usize = PROCESS + STRUCT;
const BUNDLE: usize = PROCESS_META + STRUCT;
const BUNDLE_META: usize = BUNDLE + STRUCT;
const POOL: usize = BUNDLE_META + STRUCT;
const POOL_META: usize = POOL + STRUCT;
const DICTIONARY: usize = POOL_META + STRUCT;
const DICTIONARY_META: usize = DICTIONARY + STRUCT;
const ATTRIBUTED: usize = DICTIONARY_META + STRUCT;
const ATTRIBUTED_META: usize = ATTRIBUTED + STRUCT;
const CACHE: usize = ATTRIBUTED_META + STRUCT;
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
    /// 登録するクラス (`NSString`、定数の文字列のクラス、`NSProcessInfo`、`NSBundle`、`NSAutoreleasePool`、`NSDictionary`、
    /// `NSAttributedString`)。
    pub classes: [Definition; 7],
}

impl Framework {
    /// `name` の番地。
    ///
    /// # 契約
    /// - 後: この頁にある名前なら番地 @test(sake-mac-core foundation::library::tests::every_name_has_its_place)
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<u64> {
        named(&self.symbols, name)
    }
}

/// `base` に置く Foundation。`object` は libobjc の `NSObject` のクラス、`pools` は libobjc の待ち行列の関数。
///
/// # 契約
/// - 後: 取り込める名前と、`NSObject` の下の `NSString` と定数の文字列のクラス @test(sake-mac-core foundation::library::tests::every_name_has_its_place)
#[must_use]
pub fn framework(base: u64, object: Root, pools: Pools) -> Framework {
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
    // mov r10, rcx (四つめの引数。syscall は RCX を壊す) ; ホストを呼ぶ
    let mut fourth = |info| {
        let at = code.begin();
        code.put(&[0x49, 0x89, 0xCA]);
        code.host(Call::Info(info));
        code.put(&[0xC3]);
        at
    };
    let [logged, localized] = [fourth(Info::Log), fourth(Info::Localized)];
    let [process_info, process_name, main_bundle] = [Info::ProcessInfo, Info::ProcessName, Info::MainBundle].map(|info| code.ask(Call::Info(info)));
    let mut data = Vec::new();
    // クラス: isa はメタクラス。上のクラスは表 (`classes`) で決めるので、ここでは 0
    for meta in [place(STRING_META), place(STRING_META), place(CONSTANT_META), place(STRING_META), place(PROCESS_META), place(STRING_META), place(BUNDLE_META), place(STRING_META), place(POOL_META), place(STRING_META), place(DICTIONARY_META), place(STRING_META), place(ATTRIBUTED_META), place(STRING_META)] {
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
    let plain = |at, meta, name: &[u8], method: (&[u8], u64), class_method: (&[u8], u64)| Definition {
        at: place(at),
        meta: place(meta),
        superclass: Some(object.0),
        name: name.to_vec(),
        instance_start: 8,
        instance_size: 8,
        methods: vec![(method.0.to_vec(), method.1)],
        class_methods: vec![(class_method.0.to_vec(), class_method.1)],
        ivars: Vec::new(),
    };
    let process = plain(PROCESS, PROCESS_META, b"NSProcessInfo", (b"processName", process_name), (b"processInfo", process_info));
    let bundle = plain(BUNDLE, BUNDLE_META, b"NSBundle", (b"localizedStringForKey:value:table:", localized), (b"mainBundle", main_bundle));
    let pool = Definition { at: place(POOL), meta: place(POOL_META), superclass: Some(object.0), name: b"NSAutoreleasePool".to_vec(), instance_start: 8, instance_size: 16, methods: pool::methods(&mut code, pools), ..Definition::default() };
    let [dictionary_class, attributed_methods] = values::tables(&mut code);
    let valued = |at, meta, name: &[u8], methods, class_methods| Definition { at: place(at), meta: place(meta), superclass: Some(object.0), name: name.to_vec(), instance_start: 8, instance_size: 8, methods, class_methods, ivars: Vec::new() };
    let dictionary = valued(DICTIONARY, DICTIONARY_META, b"NSDictionary", Methods::new(), dictionary_class);
    let attributed = valued(ATTRIBUTED, ATTRIBUTED_META, b"NSAttributedString", attributed_methods, Methods::new());
    let symbols: Vec<(&'static [u8], u64)> = vec![
        (b"_NSLog", logged),
        (b"_OBJC_CLASS_$_NSProcessInfo", place(PROCESS)),
        (b"_OBJC_METACLASS_$_NSProcessInfo", place(PROCESS_META)),
        (b"_OBJC_CLASS_$_NSBundle", place(BUNDLE)),
        (b"_OBJC_METACLASS_$_NSBundle", place(BUNDLE_META)),
        (b"_OBJC_CLASS_$_NSString", place(STRING)),
        (b"_OBJC_METACLASS_$_NSString", place(STRING_META)),
        (b"___CFConstantStringClassReference", place(CONSTANT)),
        (b"_OBJC_CLASS_$_NSAutoreleasePool", place(POOL)),
        (b"_OBJC_METACLASS_$_NSAutoreleasePool", place(POOL_META)),
        (b"_OBJC_CLASS_$_NSDictionary", place(DICTIONARY)),
        (b"_OBJC_METACLASS_$_NSDictionary", place(DICTIONARY_META)),
        (b"_OBJC_CLASS_$_NSAttributedString", place(ATTRIBUTED)),
        (b"_OBJC_METACLASS_$_NSAttributedString", place(ATTRIBUTED_META)),
    ];
    Framework { code: code.bytes, data, symbols, classes: [string, constant, process, bundle, pool, dictionary, attributed] }
}

#[cfg(test)]
mod tests;
