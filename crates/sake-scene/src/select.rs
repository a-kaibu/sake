//! 部品の名指し。

use core::fmt;
use core::str::FromStr;

use super::{Element, Id, Scene, Text};

/// 部品の名指し。
///
/// 書き方は三つ: `#65540` (ハンドル)、`button "OK"` (役割と名前)、`"OK"` (名前)。名前は木の文字の形 ([`Text`] の
/// `Display`) で書く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selector {
    /// ハンドル。
    Id(Id),
    /// 名前と、あれば役割。
    Named {
        /// 役割の名前 ([`super::Kind::name`])。
        role: Option<String>,
        /// 名前。
        name: Text,
    },
}

/// 名指しとして読めない文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

impl FromStr for Selector {
    type Err = Unreadable;

    fn from_str(text: &str) -> Result<Selector, Unreadable> {
        let text = text.trim();
        if let Some(number) = text.strip_prefix('#') {
            return number.parse().map(|id| Selector::Id(Id(id))).map_err(|_| Unreadable);
        }
        let (role, quoted) = text.split_at(text.find('"').ok_or(Unreadable)?);
        let name = Text::unquote(quoted).ok_or(Unreadable)?;
        let role = role.trim();
        if role.contains(char::is_whitespace) {
            return Err(Unreadable);
        }
        Ok(Selector::Named { role: (!role.is_empty()).then(|| role.to_owned()), name })
    }
}

impl fmt::Display for Selector {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Selector::Id(Id(id)) => write!(out, "#{id}"),
            Selector::Named { role: None, name } => write!(out, "{name}"),
            Selector::Named { role: Some(role), name } => write!(out, "{role} {name}"),
        }
    }
}

/// 名指しで一つに決まらない理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Miss {
    /// 合う部品が無い。
    Nothing,
    /// 合う部品が二つ以上ある。値はそれらのハンドル。
    Several(Vec<Id>),
}

impl Scene {
    /// `selector` に合う、ただ一つの部品。
    ///
    /// # Errors
    ///
    /// 合う部品が無いか、二つ以上ある。
    pub fn find(&self, selector: &Selector) -> Result<&Element, Miss> {
        let mut found = self.elements().filter(|element| match selector {
            Selector::Id(id) => element.id == *id,
            Selector::Named { role, name } => element.name == *name && role.as_deref().is_none_or(|role| role == element.kind.name()),
        });
        let first = found.next().ok_or(Miss::Nothing)?;
        match found.next() {
            None => Ok(first),
            Some(second) => Err(Miss::Several([first.id, second.id].into_iter().chain(found.map(|element| element.id)).collect())),
        }
    }
}
