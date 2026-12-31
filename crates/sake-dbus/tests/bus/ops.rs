//! 接続に送る操作と、その伝文を作る。

use proptest::prelude::*;
use sake_dbus::message::{Kind, Message};
use sake_dbus::names::{BusName, Interface, Member, ObjectPath};
use sake_dbus::value::{Atom, Value};

use crate::peer::bus_call;

pub(crate) const CLIENTS: usize = 3;

/// 名前の宛先の番号の範囲: 頼む名前、接続の名前、無い名前。
const TARGETS: usize = 7;

const NAMES: [&str; 3] = ["a.b", "a.b.c", "d.e"];

const RULES: [&str; 23] = [
    "arg0='1',arg1='1',arg2='1',arg3='1',arg4='1',arg5='1',arg6='1',arg7='1',arg8='1',arg9='1',arg10='1',arg11='1',arg12='1',arg13='1',arg14='1',arg15='1',arg16='1',bogus=1",
    "",
    "type='signal'",
    "type='signal',sender='org.freedesktop.DBus'",
    "type='signal',member='NameOwnerChanged',arg0='a.b'",
    "member='NameOwnerChanged',arg0namespace='a.b'",
    "arg0namespace=a",
    "sender='a.b'",
    "interface='x.Y'",
    "interface=x.Y,member=Ping",
    "path='/x/y'",
    "path_namespace='/x'",
    "path_namespace='/'",
    "arg0='one'",
    "arg1='two'",
    "arg0path='/x/'",
    "arg0path='/x/y'",
    "eavesdrop='true'",
    "eavesdrop='true',type='method_call'",
    "destination=':1.1',eavesdrop=true",
    "member=Ping,eavesdrop='false'",
    "type='error'",
    "type='method_return'",
];

/// 解き方の端の規則。
fn odd_rule() -> impl Strategy<Value = String> {
    let key = prop_oneof![
        Just("type"),
        Just("sender"),
        Just("interface"),
        Just("destination"),
        Just("member"),
        Just("path"),
        Just("path_namespace"),
        Just("arg0"),
        Just("arg0x1f"),
        Just("arg010path"),
        Just("arg09"),
        Just("arg+1"),
        Just("arg-1"),
        Just("arg"),
        Just("arg63"),
        Just("arg64"),
        Just("arg1namespace"),
        Just("arg0namespace"),
        Just("arg2path"),
        Just("eavesdrop"),
        Just("nothing"),
        Just(""),
    ];
    let value = prop_oneof![
        Just("'signal'"),
        Just("signal"),
        Just("'/x'"),
        Just("/x"),
        Just("'a.b'"),
        Just("true"),
        Just("''"),
        Just("'"),
        Just("a\\'b"),
        Just("'a,b'"),
        Just("si'gn'al"),
        Just(" signal"),
        Just("a"),
        Just("a..b"),
        Just("1a"),
        Just(":1.1"),
        Just("/x/"),
        Just("error"),
        Just("a\\,b"),
        Just("a\\b"),
        Just("'x',"),
    ];
    let part = (prop_oneof![Just(""), Just(" ")], key, prop_oneof![4 => Just("="), 1 => Just(""), 1 => Just(" = ")], value).prop_map(|(space, key, equals, value)| format!("{space}{key}{equals}{value}"));
    (proptest::collection::vec(part, 0..3), prop_oneof![Just(""), Just(",")]).prop_map(|(parts, tail)| parts.join(",") + tail)
}

fn rule() -> impl Strategy<Value = String> {
    prop_oneof![6 => (0..RULES.len()).prop_map(|at| RULES[at].to_owned()), 1 => odd_rule()]
}

/// 接続の一つの操作。
#[derive(Clone, Debug)]
pub(crate) enum Op {
    Request(usize, u32),
    Release(usize),
    HasOwner(usize),
    Owner(usize),
    Start(usize),
    List,
    Add(String),
    Remove(String),
    Signal { to: Option<usize>, argument: usize },
    Call { to: usize, flags: u8 },
    Unknown,
    /// 受け取った呼び出しに応える。無ければ、頼まれていない返事を `to` に送る。
    Answer { to: usize, error: bool },
    Reopen,
}

pub(crate) fn operation() -> impl Strategy<Value = (usize, bool, Op)> {
    let target = 0..TARGETS;
    let op = prop_oneof![
        4 => (0..NAMES.len(), 0..8_u32).prop_map(|(name, flags)| Op::Request(name, flags)),
        2 => (0..NAMES.len()).prop_map(Op::Release),
        1 => target.clone().prop_map(Op::HasOwner),
        1 => target.clone().prop_map(Op::Owner),
        1 => (0..=TARGETS).prop_map(Op::Start),
        1 => Just(Op::List),
        4 => rule().prop_map(Op::Add),
        1 => rule().prop_map(Op::Remove),
        4 => (proptest::option::of(target.clone()), 0..6_usize).prop_map(|(to, argument)| Op::Signal { to, argument }),
        4 => (target, 0..4_u8).prop_map(|(to, flags)| Op::Call { to, flags }),
        1 => Just(Op::Unknown),
        3 => (0..TARGETS, any::<bool>()).prop_map(|(to, error)| Op::Answer { to, error }),
        1 => Just(Op::Reopen),
    ];
    (0..CLIENTS, proptest::bool::weighted(0.1), op)
}

/// `at` 番目の宛先の名前: 頼む名前、接続の名前、無い名前。
fn target(at: usize, unique: &[String]) -> String {
    NAMES.get(at).map(|name| (*name).to_owned()).or_else(|| unique.get(at.checked_sub(NAMES.len())?).cloned()).unwrap_or_else(|| "no.one".to_owned())
}

fn text(value: &str) -> Value {
    Value::Atom(Atom::String(value.to_owned()))
}

fn driver(member: &str, serial: u32, body: Vec<Value>) -> Message {
    Message { body, ..bus_call(member, serial) }
}

pub(crate) fn built(op: &Op, serial: u32, unique: &[String], asked: Option<&(BusName, u32)>) -> Message {
    let path = ObjectPath::new("/x/y").unwrap();
    let interface = Interface::new("x.Y").unwrap();
    let member = Member::new("Ping").unwrap();
    match op {
        Op::Request(name, flags) => driver("RequestName", serial, vec![text(NAMES[*name]), Value::Atom(Atom::Uint32(*flags))]),
        Op::Release(name) => driver("ReleaseName", serial, vec![text(NAMES[*name])]),
        Op::HasOwner(at) => driver("NameHasOwner", serial, vec![text(&target(*at, unique))]),
        Op::Owner(at) => driver("GetNameOwner", serial, vec![text(&target(*at, unique))]),
        Op::Start(at) => driver("StartServiceByName", serial, vec![text(&if *at == TARGETS { "org.freedesktop.DBus".to_owned() } else { target(*at, unique) }), Value::Atom(Atom::Uint32(0))]),
        Op::List => driver("ListNames", serial, Vec::new()),
        Op::Add(rule) => driver("AddMatch", serial, vec![text(rule)]),
        Op::Remove(rule) => driver("RemoveMatch", serial, vec![text(rule)]),
        Op::Unknown => driver("NoSuchMethod", serial, Vec::new()),
        Op::Signal { to, argument } => {
            let first = [text("one"), text("a.b.c"), text("/x/y/z"), text("/x/"), Value::Atom(Atom::ObjectPath(ObjectPath::new("/x/y").unwrap())), Value::Atom(Atom::Uint32(1))];
            Message {
                kind: Kind::Signal { path, interface, member },
                flags: 0,
                serial,
                destination: to.map(|at| BusName::new(&target(at, unique)).unwrap()),
                sender: None,
                body: vec![first[*argument].clone(), text("two")],
            }
        }
        Op::Call { to, flags } => Message {
            kind: Kind::Call { path, interface: Some(interface), member },
            flags: *flags,
            serial,
            destination: Some(BusName::new(&target(*to, unique)).unwrap()),
            sender: None,
            body: Vec::new(),
        },
        Op::Answer { to, error } => {
            let (destination, reply_to) = asked.map_or_else(|| (target(*to, unique), 999), |(caller, serial)| (caller.as_str().to_owned(), *serial));
            let kind = if *error { Kind::Error { name: interface, reply_to } } else { Kind::Return { reply_to } };
            Message { kind, flags: 1, serial, destination: Some(BusName::new(&destination).unwrap()), sender: None, body: Vec::new() }
        }
        Op::Reopen => bus_call("Hello", serial),
    }
}
