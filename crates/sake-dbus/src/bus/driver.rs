//! バス (`org.freedesktop.DBus`) への呼び出し。

use super::route::{Answer, string};
use super::rule::{self, Malformed, Rule};
use super::{Bus, DRIVER, Peer, Stopped};
use crate::message::{Kind, Message, NO_REPLY_EXPECTED};
use crate::names::{BusName, Interface};
use crate::signature::{Basic, Type};
use crate::value::{Array, Atom, Value};

/// 一つの接続の規則の数の上限 (session のバス)。
const RULES: usize = 50_000;

const INVALID: &str = "org.freedesktop.DBus.Error.InvalidArgs";

const fn number(value: u32) -> Value {
    Value::Atom(Atom::Uint32(value))
}

impl Bus {
    /// バスへの呼び出し。失敗を返さなかったら `true`。
    pub(super) fn drive(&mut self, peer: Peer, message: &Message) -> Result<bool, Stopped> {
        let Kind::Call { interface, member, .. } = &message.kind else { return Ok(true) };
        let interface = interface.as_ref().map(Interface::as_str);
        if interface.is_some_and(|interface| interface != DRIVER) {
            return Err(Stopped(format!("{interface:?}.{}", member.as_str())));
        }
        let arguments = message.body.as_slice();
        let answer: Answer = match (member.as_str(), arguments) {
            ("Hello", []) => {
                if self.peers.get(&peer).is_some_and(|connection| connection.name.is_some()) {
                    Err("org.freedesktop.DBus.Error.Failed")
                } else if let Some(name) = self.greet(peer) {
                    self.answer(peer, message.serial, Ok(vec![string(name.as_str())]));
                    self.moved(name.as_str(), None, Some(peer));
                    return Ok(true);
                } else {
                    Err("org.freedesktop.DBus.Error.Failed")
                }
            }
            ("RequestName", [Value::Atom(Atom::String(name)), Value::Atom(Atom::Uint32(flags))]) => match BusName::new(name) {
                Ok(name) if !name.as_str().starts_with(':') && name.as_str() != DRIVER => Ok(vec![number(self.request(peer, &name, *flags))]),
                _ => Err(INVALID),
            },
            ("ReleaseName", [Value::Atom(Atom::String(name))]) => match BusName::new(name) {
                Ok(name) if !name.as_str().starts_with(':') && name.as_str() != DRIVER => Ok(vec![number(self.release(peer, &name))]),
                _ => Err(INVALID),
            },
            ("NameHasOwner", [Value::Atom(Atom::String(name))]) => Ok(vec![Value::Atom(Atom::Boolean(name == DRIVER || self.holder(name).is_some()))]),
            ("GetNameOwner", [Value::Atom(Atom::String(name))]) => match self.holder(name) {
                _ if name == DRIVER => Ok(vec![string(DRIVER)]),
                Some(holder) => Ok(vec![string(&self.unique(holder))]),
                None => Err("org.freedesktop.DBus.Error.NameHasNoOwner"),
            },
            // 本物は持ち主を調べる前に起こし方 (service ファイル) を探し、無ければ失敗にする。動いている名前もバス自身の名前も同じ。
            ("StartServiceByName", [Value::Atom(Atom::String(_)), Value::Atom(Atom::Uint32(_))]) => Err("org.freedesktop.DBus.Error.ServiceUnknown"),
            ("ListNames", []) => {
                let mut names = vec![string(DRIVER)];
                names.extend(self.peers.values().filter_map(|connection| connection.name.as_ref()).map(|name| string(name.as_str())));
                names.extend(self.names.keys().map(|name| string(name.as_str())));
                Array::new(Type::Basic(Basic::String), names).map(|names| vec![Value::Array(names)]).map_err(|_| INVALID)
            }
            ("GetId", []) => Ok(vec![string(&self.guid)]),
            ("AddMatch", [Value::Atom(Atom::String(text))]) if text.len() > rule::LENGTH || self.peers.get(&peer).is_some_and(|connection| connection.rules.len() >= RULES) => {
                Err("org.freedesktop.DBus.Error.LimitsExceeded")
            }
            ("AddMatch", [Value::Atom(Atom::String(text))]) => match (Rule::parse(text), self.peers.get_mut(&peer)) {
                (Ok(rule), Some(connection)) => {
                    connection.rules.push(rule);
                    Ok(Vec::new())
                }
                (Err(Malformed), _) | (_, None) => Err("org.freedesktop.DBus.Error.MatchRuleInvalid"),
            },
            ("RemoveMatch", [Value::Atom(Atom::String(text))]) => match (Rule::parse(text), self.peers.get_mut(&peer)) {
                (Ok(rule), Some(connection)) => match connection.rules.iter().rposition(|known| *known == rule) {
                    Some(at) => {
                        connection.rules.remove(at);
                        Ok(Vec::new())
                    }
                    None => Err("org.freedesktop.DBus.Error.MatchRuleNotFound"),
                },
                (Err(Malformed), _) | (_, None) => Err("org.freedesktop.DBus.Error.MatchRuleInvalid"),
            },
            ("ListActivatableNames" | "ListQueuedOwners" | "UpdateActivationEnvironment" | "GetConnectionUnixUser" | "GetConnectionUnixProcessID" | "GetAdtAuditSessionData" | "GetConnectionSELinuxSecurityContext" | "ReloadConfig" | "GetConnectionCredentials", _) => {
                return Err(Stopped(member.as_str().to_owned()));
            }
            ("Hello" | "RequestName" | "ReleaseName" | "NameHasOwner" | "GetNameOwner" | "ListNames" | "GetId" | "AddMatch" | "RemoveMatch" | "StartServiceByName", _) => Err(INVALID),
            _ => Err("org.freedesktop.DBus.Error.UnknownMethod"),
        };
        let succeeded = answer.is_ok();
        // 本物が返事を求めない呼び出しに返さないのは、中身の無い返事だけ (値のある返事と誤りは返す)。
        if message.flags & NO_REPLY_EXPECTED == 0 || !answer.as_ref().is_ok_and(Vec::is_empty) {
            self.answer(peer, message.serial, answer);
        }
        Ok(succeeded)
    }
}
