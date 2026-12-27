//! マッチの規則 (「Match Rules」)。解き方・比べ方・当て方は dbus-daemon 1.14 の `bus/signals.c` に合わせる。

use sake_num::{Absent, OrAbsent as _};

use crate::message::{Kind, Message};
use crate::names::{BusName, Interface, Member, ObjectPath};
use crate::value::{Atom, Value};

/// 読む欄の数の上限。
const ENTRIES: usize = 16;

/// 引数の番号の上限。
const ARGUMENTS: u64 = 63;

/// 規則の文の長さの上限。
pub(super) const LENGTH: usize = 1024;

/// 引数の条件。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Argument {
    /// `argN`: 同じ文字列。
    Equal(String),
    /// `argNpath`: 同じか、`/` で終わる方がもう片方の頭。
    Path(String),
    /// `arg0namespace`: 同じ名前か、その下の名前。
    Namespace(String),
}

/// 一つの規則。無い欄は何にでも当たる。
#[derive(Clone, Debug, Default)]
pub(super) struct Rule {
    kind: Option<u8>,
    sender: Option<String>,
    interface: Option<String>,
    member: Option<String>,
    path: Option<String>,
    namespace: Option<String>,
    destination: Option<String>,
    arguments: Vec<(u64, Argument)>,
    eavesdrop: bool,
}

/// 外す規則を探す比べ方。本物は `path_namespace` の中身を比べず、あるかどうかだけを見る。
impl PartialEq for Rule {
    fn eq(&self, other: &Rule) -> bool {
        (self.kind, &self.sender, &self.interface, &self.member, &self.path) == (other.kind, &other.sender, &other.interface, &other.member, &other.path)
            && self.namespace.is_some() == other.namespace.is_some()
            && (&self.destination, &self.arguments, self.eavesdrop) == (&other.destination, &other.arguments, other.eavesdrop)
    }
}

/// 規則の形でない。
pub(super) struct Malformed;

/// 値を読む。`'` で囲んだ所はそのまま、外の `\'` は `'` (ほかの字の前の `\` はそのまま)。値の終わりの `,` の後ろを返す。
fn value(text: &str) -> Result<(String, &str), Malformed> {
    let mut found = String::new();
    let mut quoted = false;
    let mut escaped = false;
    for (at, letter) in text.char_indices() {
        if escaped {
            if letter != '\'' {
                found.push('\\');
            }
            found.push(letter);
            escaped = false;
            continue;
        }
        match letter {
            '\'' => quoted = !quoted,
            ',' if !quoted => return Ok((found, text.get(at.saturating_add(1)..).absent(Absent::PastEnd, ""))),
            '\\' if !quoted => escaped = true,
            other => found.push(other),
        }
    }
    if escaped {
        found.push('\\');
    }
    if quoted { Err(Malformed) } else { Ok((found, "")) }
}

/// `strtoul` の底 0 と同じ読み方の番号と、後ろの語。負の数は大きな数になるので、上限で断れる。
fn number(text: &str) -> Option<(u64, &str)> {
    let (negative, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').absent(Absent::NotFound, text)),
    };
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")).filter(|rest| rest.starts_with(|letter: char| letter.is_ascii_hexdigit()));
    let (radix, digits) = match hex {
        Some(rest) => (16, rest),
        None if text.starts_with('0') => (8, text),
        None => (10, text),
    };
    let end = digits.find(|letter: char| !letter.is_digit(radix)).absent(Absent::NotFound, digits.len());
    let (digits, rest) = digits.split_at_checked(end)?;
    let found = u64::from_str_radix(digits, radix).ok()?;
    Some((if negative { found.wrapping_neg() } else { found }, rest))
}

fn named(found: String, valid: impl Fn(&str) -> bool) -> Result<String, Malformed> {
    if valid(&found) { Ok(found) } else { Err(Malformed) }
}

fn once<T>(field: &mut Option<T>, found: T) -> Result<(), Malformed> {
    if field.replace(found).is_some() { Err(Malformed) } else { Ok(()) }
}

/// 同じ名前か、`separator` で区切った下の名前か。
fn below(name: &str, namespace: &str, separator: char) -> bool {
    name.strip_prefix(namespace).is_some_and(|rest| rest.is_empty() || rest.starts_with(separator) || namespace.ends_with(separator))
}

impl Rule {
    pub(super) fn parse(text: &str) -> Result<Rule, Malformed> {
        let mut rule = Rule::default();
        let blank = |letter: char| letter.is_ascii_whitespace();
        let mut rest = text;
        // 本物は、始めの 16 の欄より後ろを読まない。
        for _ in 0..ENTRIES {
            rest = rest.trim_start_matches(blank);
            let (key, after) = rest.split_at(rest.find(|letter: char| letter == '=' || blank(letter)).absent(Absent::NotFound, rest.len()));
            // 本物は、空の鍵で読むのをやめる。
            if key.is_empty() {
                break;
            }
            let (found, after) = value(after.trim_start_matches(blank).strip_prefix('=').ok_or(Malformed)?)?;
            match key {
                "type" => {
                    let kind = match found.as_str() {
                        "method_call" => 1,
                        "method_return" => 2,
                        "error" => 3,
                        "signal" => 4,
                        _ => return Err(Malformed),
                    };
                    once(&mut rule.kind, kind)?;
                }
                "sender" => once(&mut rule.sender, named(found, |name| BusName::new(name).is_ok())?)?,
                "interface" => once(&mut rule.interface, named(found, |name| Interface::new(name).is_ok())?)?,
                "member" => once(&mut rule.member, named(found, |name| Member::new(name).is_ok())?)?,
                "path" | "path_namespace" => {
                    if rule.path.is_some() || rule.namespace.is_some() {
                        return Err(Malformed);
                    }
                    let found = Some(named(found, |name| ObjectPath::new(name).is_ok())?);
                    if key == "path" { rule.path = found } else { rule.namespace = found }
                }
                "destination" => once(&mut rule.destination, named(found, |name| BusName::new(name).is_ok())?)?,
                // 何度書いてもよく、後のものが残る。
                "eavesdrop" => {
                    rule.eavesdrop = match found.as_str() {
                        "true" => true,
                        "false" => false,
                        _ => return Err(Malformed),
                    };
                }
                _ => {
                    let (number, suffix) = key.strip_prefix("arg").and_then(number).ok_or(Malformed)?;
                    let condition = match suffix {
                        "" => Argument::Equal(found),
                        "path" => Argument::Path(found),
                        // 名前空間は、要素が一つでもよい。
                        _ if key == "arg0namespace" => Argument::Namespace(named(found, |name| BusName::new(&format!("{name}.a")).is_ok())?),
                        _ => return Err(Malformed),
                    };
                    if number > ARGUMENTS || rule.arguments.iter().any(|(known, _)| *known == number) {
                        return Err(Malformed);
                    }
                    rule.arguments.push((number, condition));
                }
            }
            rest = after;
        }
        rule.arguments.sort_by_key(|(number, _)| *number);
        Ok(rule)
    }

    /// `message` に当たるか。`sends` は送った接続が、`receives` は宛先の接続がその名前を持つか。
    pub(super) fn matches(&self, message: &Message, sends: impl Fn(&str) -> bool, receives: impl Fn(&str) -> bool) -> bool {
        // 宛先のある伝文は、盗み聞きを頼んだ規則にだけ当たる。
        if message.destination.is_some() && !self.eavesdrop {
            return false;
        }
        let (kind, path, interface, member) = match &message.kind {
            Kind::Call { path, interface, member } => (1, Some(path), interface.as_ref(), Some(member)),
            Kind::Return { .. } => (2, None, None, None),
            Kind::Error { .. } => (3, None, None, None),
            Kind::Signal { path, interface, member } => (4, Some(path), Some(interface), Some(member)),
        };
        let same = |wanted: &Option<String>, found: Option<&str>| wanted.as_ref().is_none_or(|wanted| found == Some(wanted.as_str()));
        self.kind.is_none_or(|wanted| wanted == kind)
            && self.sender.as_ref().is_none_or(|wanted| sends(wanted))
            && same(&self.interface, interface.map(Interface::as_str))
            && same(&self.member, member.map(Member::as_str))
            && same(&self.path, path.map(ObjectPath::as_str))
            && self.destination.as_ref().is_none_or(|wanted| receives(wanted))
            && self.namespace.as_ref().is_none_or(|wanted| path.is_some_and(|path| below(path.as_str(), wanted, '/')))
            && self.arguments.iter().all(|(number, wanted)| {
                let Some(Value::Atom(found)) = usize::try_from(*number).ok().and_then(|number| message.body.get(number)) else { return false };
                match (wanted, found) {
                    (Argument::Equal(wanted), Atom::String(found)) => wanted == found,
                    (Argument::Path(wanted), Atom::String(found)) => paths(wanted, found),
                    (Argument::Path(wanted), Atom::ObjectPath(found)) => paths(wanted, found.as_str()),
                    (Argument::Namespace(wanted), Atom::String(found)) => found.strip_prefix(wanted.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')),
                    _ => false,
                }
            })
    }
}

/// `argNpath` の当たり方。
fn paths(one: &str, other: &str) -> bool {
    one == other || (one.ends_with('/') && other.starts_with(one)) || (other.ends_with('/') && one.starts_with(other))
}
