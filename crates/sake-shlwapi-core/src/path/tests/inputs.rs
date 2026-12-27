//! 性質の試験が使う入力の作り方。

use super::*;

/// 932 の先頭のバイト。
pub(super) fn lead(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9F | 0xE0..=0xFC)
}

/// 三つの形。
pub(super) fn form() -> impl Strategy<Value = Form> {
    prop_oneof![Just(Form::Wide), Just(Form::Ansi(Walk::Single)), Just(Form::Ansi(Walk::Paired(lead)))]
}

/// 根や接頭辞の出やすい、終わりの 0 でない単位の列。
pub(super) fn text() -> impl Strategy<Value = Vec<u16>> {
    let unit = prop_oneof![prop::sample::select("\\/:.?\" *{}-CUNaz09".encode_utf16().collect::<Vec<u16>>()), 1u16..0x100];
    let head = prop::sample::select(vec!["", "\\\\", "C:", "C:\\", "\\\\?\\", "\\\\?\\UNC\\", "\\\\?\\Volume{", "\""]);
    let body = prop_oneof![prop::collection::vec(unit.clone(), 0..24), prop::collection::vec(unit, 250..270)];
    (head, body).prop_map(|(head, body)| head.encode_utf16().chain(body).collect())
}

/// 区切りも空白も `.` も持たない名前。
pub(super) fn name() -> impl Strategy<Value = Vec<u16>> {
    prop::collection::vec(prop::sample::select("abcXYZ019_-".encode_utf16().collect::<Vec<u16>>()), 1..6)
}

/// 終わりの 0 の前まで。
pub(super) fn held(buffer: &Buffer) -> Vec<u16> {
    buffer.units().iter().copied().take_while(|&unit| unit != 0).collect()
}

/// 根の形。
#[derive(Clone, Debug)]
pub(super) enum Root {
    /// 根の無い道筋。
    Bare,
    /// 今のドライブの根。
    Slash,
    /// ドライブの根 `C:\`。
    Drive(char),
    /// `\\server\share`。
    Share(String, String),
}

impl Root {
    /// 根の字。部分が続くときは、間の `\` まで。
    pub(super) fn text(&self, followed: bool) -> String {
        match self {
            Root::Bare => String::new(),
            Root::Slash => "\\".to_owned(),
            Root::Drive(letter) => format!("{letter}:\\"),
            Root::Share(server, share) => format!("\\\\{server}\\{share}{}", if followed { "\\" } else { "" }),
        }
    }

    /// W の接頭辞を付けた根の字 (付けられる形だけ)。
    pub(super) fn prefixed(&self, followed: bool) -> Option<String> {
        match self {
            Root::Bare | Root::Slash => None,
            Root::Drive(_) => Some(format!("\\\\?\\{}", self.text(followed))),
            Root::Share(..) => Some(format!("\\\\?\\UNC{}", self.text(followed).strip_prefix('\\')?)),
        }
    }
}

/// 部分の名前。
pub(super) fn word() -> impl Strategy<Value = String> {
    "[abcXYZ019_-]{1,5}"
}

/// 根と、その後ろの名前の並び。
pub(super) fn built() -> impl Strategy<Value = (Root, Vec<String>)> {
    let root = prop_oneof![Just(Root::Bare), Just(Root::Slash), prop::char::ranges(vec!['a'..='z', 'A'..='Z'].into()).prop_map(Root::Drive), (word(), word()).prop_map(|(server, share)| Root::Share(server, share))];
    (root, prop::collection::vec(word(), 0..4))
}

/// 単位の列。
pub(super) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `text` に `change` を施した後の、終わりの 0 の前まで。
pub(super) fn changed(text: &str, change: impl FnOnce(&[u16], &mut Buffer)) -> String {
    let text = wide(text);
    let mut buffer = Buffer::new(&text);
    change(&text, &mut buffer);
    held(&buffer).into_iter().filter_map(|unit| char::from_u32(unit.into())).collect()
}
