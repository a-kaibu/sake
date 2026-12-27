//! 名前の形 (「Valid Object Paths」「Valid Names」)。作る時に確かめるので、持っている値はいつも正しい。

use crate::Invalid;

/// バスの名・インタフェースの名・部材の名の長さの上限。
const LENGTH: usize = 255;

/// 英字・数字・下線 (と `also`) だけの、空でない要素か。`digits` は数字で始められるか。
fn element(text: &str, also: &[u8], digits: bool) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || also.contains(&byte);
    text.bytes().next().is_some_and(|first| digits || !first.is_ascii_digit()) && text.bytes().all(allowed)
}

/// 点で区切った、二つ以上の要素の名前か。
fn dotted(text: &str, also: &[u8], digits: bool) -> bool {
    text.len() <= LENGTH && text.contains('.') && text.split('.').all(|part| element(part, also, digits))
}

/// `:` の後ろの形。dbus-daemon は点を求めず、点の後ろに名前の文字があることだけを求める。
fn unique(text: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    let bytes = text.as_bytes();
    bytes.iter().enumerate().all(|(at, &byte)| allowed(byte) || (byte == b'.' && bytes.get(at.saturating_add(1)).copied().is_some_and(allowed)))
}

macro_rules! name {
    ($(#[$about:meta])* $name:ident, $check:expr) => {
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            /// 形の合わない名は作れない。
            pub fn new(text: &str) -> Result<$name, Invalid> {
                let check: fn(&str) -> bool = $check;
                if check(text) { Ok($name(text.to_owned())) } else { Err(Invalid::Name) }
            }

            /// 名前の字句。
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

name!(
    /// `/` か、`/` で区切った要素の列。
    ObjectPath,
    |text| text == "/" || text.strip_prefix('/').is_some_and(|rest| rest.split('/').all(|part| element(part, b"", true)))
);
name!(
    /// インタフェースの名と、誤りの名。
    Interface,
    |text| dotted(text, b"", false)
);
name!(
    /// メソッドとシグナルの名。
    Member,
    |text| text.len() <= LENGTH && element(text, b"", false)
);
name!(
    /// 接続を指す名。`:` で始まるのはバスの付けた名。
    BusName,
    |text| match text.strip_prefix(':') {
        Some(numbered) => text.len() <= LENGTH && unique(numbered),
        None => dotted(text, b"-", false),
    }
);
