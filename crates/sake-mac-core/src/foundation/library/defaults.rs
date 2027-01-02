//! `NSUserDefaults`: 値はホストが持つ。

use crate::foundation::library::Kind;
use crate::objc::Methods;
use crate::objc::library::{Call, Code};

/// `NSUserDefaults` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preference {
    /// `+standardUserDefaults`
    Standard,
    /// `-registerDefaults:`
    Register,
    /// `-objectForKey:`
    Object,
    /// `-stringForKey:`
    Text,
    /// `-arrayForKey:`
    Array,
    /// `-dictionaryForKey:`
    Dictionary,
    /// `-boolForKey:` など。
    Read(Kind),
    /// `-setObject:forKey:`
    SetObject,
    /// `-setBool:forKey:` など。
    Write(Kind),
    /// `-removeObjectForKey:`
    Remove,
    /// `-synchronize`
    Synchronize,
}

/// 型ごとの、読むメソッドと書くメソッドの名前。
const KINDS: [(Kind, &[u8], &[u8]); 4] = [
    (Kind::Bool, b"boolForKey:", b"setBool:forKey:"),
    (Kind::Integer, b"integerForKey:", b"setInteger:forKey:"),
    (Kind::Float, b"floatForKey:", b"setFloat:forKey:"),
    (Kind::Double, b"doubleForKey:", b"setDouble:forKey:"),
];

/// 型ごとでないインスタンスメソッドの名前。
const OTHERS: [(Preference, &[u8]); 8] = [
    (Preference::Register, b"registerDefaults:"),
    (Preference::Object, b"objectForKey:"),
    (Preference::Text, b"stringForKey:"),
    (Preference::Array, b"arrayForKey:"),
    (Preference::Dictionary, b"dictionaryForKey:"),
    (Preference::SetObject, b"setObject:forKey:"),
    (Preference::Remove, b"removeObjectForKey:"),
    (Preference::Synchronize, b"synchronize"),
];

impl Preference {
    /// 全て (番号の順)。
    pub fn every() -> impl Iterator<Item = Preference> {
        let kinds = KINDS.into_iter().flat_map(|(kind, ..)| [Self::Read(kind), Self::Write(kind)]);
        core::iter::once(Self::Standard).chain(OTHERS.into_iter().map(|(preference, _)| preference)).chain(kinds)
    }
}

/// ホストを呼んで戻る。4 番目の引数は R10 に移す (syscall は RCX を壊す)。
fn asking(code: &mut Code, preference: Preference) -> u64 {
    let at = code.begin();
    // mov r10, rcx
    code.put(&[0x49, 0x89, 0xCA]);
    code.host(Call::Preference(preference));
    code.put(&[0xC3]);
    at
}

/// インスタンスメソッドとクラスメソッドの表。
pub(super) fn tables(code: &mut Code) -> (Methods, Methods) {
    let mut instance = Methods::new();
    for (preference, name) in OTHERS {
        instance.push((name.to_vec(), asking(code, preference)));
    }
    for (kind, read, write) in KINDS {
        instance.push((read.to_vec(), asking(code, Preference::Read(kind))));
        instance.push((write.to_vec(), asking(code, Preference::Write(kind))));
    }
    let class = vec![(b"standardUserDefaults".to_vec(), asking(code, Preference::Standard))];
    (instance, class)
}
