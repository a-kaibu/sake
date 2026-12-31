//! 登録先 (at-spi2-registryd) の応え。アプリが起動の時に送る呼び出しに、本物と同じ並びの値で応える。

use sake_dbus::message::{Kind, Message, NO_REPLY_EXPECTED};
use sake_dbus::names::{BusName, Interface, Member, ObjectPath};
use sake_dbus::signature;
use sake_dbus::value::{Array, Atom, Value};
use sake_num::{Absent, OrAbsent as _};

use super::{Accessibility, Application, Stopped};

/// 登録先の名。
const REGISTRY: &str = "org.a11y.atspi.Registry";
/// 部品の木の根の道。
const ROOT: &str = "/org/a11y/atspi/accessible/root";
/// 出来事を聞く相手の表の道。
const EVENTS: &str = "/org/a11y/atspi/registry";
/// キー入力を聞く相手の表の道。
const KEYS: &str = "/org/a11y/atspi/registry/deviceeventcontroller";
/// アクセシビリティのバスの番地を答える、セッションバスの名と道。Qt はここに聞いてから、部品の木を出し始める。
const LAUNCHER: &str = "org.a11y.Bus";
const LAUNCHER_PATH: &str = "/org/a11y/bus";
/// アクセシビリティが要るかを答える性質の持ち主。
const STATUS: &str = "org.a11y.Status";
/// バスの名。
const DRIVER: &str = "org.freedesktop.DBus";

/// 定数の名が形に合わない時。
fn unreadable(what: &str) -> Stopped {
    Stopped::Registry(format!("形の合わない名 {what}"))
}

pub(super) fn name() -> Result<BusName, Stopped> {
    BusName::new(REGISTRY).map_err(|_| unreadable(REGISTRY))
}

pub(super) fn string(text: &str) -> Value {
    Value::Atom(Atom::String(text.to_owned()))
}

/// 部品の参照 (`(so)`: バスの名と道)。
pub(super) fn reference(value: &Value) -> Option<(&str, &ObjectPath)> {
    let Value::Struct(fields) = value else { return None };
    match fields.as_slice() {
        [Value::Atom(Atom::String(bus)), Value::Atom(Atom::ObjectPath(path))] => Some((bus, path)),
        _ => None,
    }
}

/// 型の署名 `element` の値の空の配列。
fn empty(element: &str) -> Result<Value, Stopped> {
    let types = signature::parse(element.as_bytes()).map_err(|_| unreadable(element))?;
    let [only] = types.as_slice() else { return Err(unreadable(element)) };
    Array::new(only.clone(), Vec::new()).map(Value::Array).map_err(|_| unreadable(element))
}

impl Accessibility {
    /// 名前を手放した接続を知るために、バスの知らせを聞く。
    pub(super) fn watch(&mut self) -> Result<(), Stopped> {
        let rule = format!("type='signal',sender='{DRIVER}',interface='{DRIVER}',member='NameOwnerChanged'");
        self.call(DRIVER, "/org/freedesktop/DBus", DRIVER, "AddMatch", vec![string(&rule)]).map(drop)
    }

    /// セッションバスの役として、[`LAUNCHER`] の名を持つ。
    pub(super) fn launch(&mut self) -> Result<(), Stopped> {
        self.call(DRIVER, "/org/freedesktop/DBus", DRIVER, "RequestName", vec![string(LAUNCHER), Value::Atom(Atom::Uint32(0))]).map(drop)
    }

    /// 登録先に届いた伝文に応える。
    pub(super) fn serve(&mut self) -> Result<(), Stopped> {
        while let Some(message) = self.bus.next(self.registry) {
            match &message.kind {
                Kind::Call { path, interface, member } => {
                    let interface = interface.as_ref().map(Interface::as_str).absent_default(Absent::Omitted);
                    self.answer(&message, path.as_str(), interface, member.as_str())?;
                }
                Kind::Signal { member, .. } => self.heard(member.as_str(), &message.body),
                Kind::Return { reply_to } => self.returned(*reply_to, &message.body)?,
                Kind::Error { name, reply_to } => self.failed(*reply_to, name.as_str())?,
            }
        }
        Ok(())
    }

    /// 持ち主の居なくなった名前のアプリを忘れる。
    fn heard(&mut self, member: &str, body: &[Value]) {
        if let ("NameOwnerChanged", [Value::Atom(Atom::String(name)), _, Value::Atom(Atom::String(new))]) = (member, body)
            && new.is_empty()
        {
            self.applications.retain(|application| application.name.as_str() != name);
        }
    }

    fn answer(&mut self, call: &Message, path: &str, interface: &str, member: &str) -> Result<(), Stopped> {
        let unhandled = || Stopped::Registry(format!("{path} {interface}.{member}"));
        let body = match (path, interface, member, call.body.as_slice()) {
            (ROOT, "org.a11y.atspi.Socket", "Embed", [plug]) => {
                let (name, root) = reference(plug).ok_or_else(unhandled)?;
                let name = BusName::new(name).map_err(|_| unhandled())?;
                let application = Application { name, root: root.clone() };
                self.number(&application)?;
                self.applications.push(application);
                let registry = self.bus.name_of(self.registry).ok_or_else(unhandled)?;
                let root = ObjectPath::new(ROOT).map_err(|_| unreadable(ROOT))?;
                vec![Value::Struct(vec![string(registry.as_str()), Value::Atom(Atom::ObjectPath(root))])]
            }
            (ROOT, "org.a11y.atspi.Socket", "Unembed", [plug]) => {
                let (name, root) = reference(plug).ok_or_else(unhandled)?;
                self.applications.retain(|application| application.name.as_str() != name || application.root != *root);
                Vec::new()
            }
            (EVENTS, REGISTRY, "GetRegisteredEvents", []) => vec![empty("(ss)")?],
            (KEYS, "org.a11y.atspi.DeviceEventController", "GetKeystrokeListeners", []) => vec![empty("(souua(iisi)u(bbb))")?],
            (KEYS, "org.a11y.atspi.DeviceEventController", "GetDeviceEventListeners", []) => vec![empty("(sou)")?],
            (LAUNCHER_PATH, LAUNCHER, "GetAddress", []) => vec![string(&self.address)],
            (LAUNCHER_PATH, "org.freedesktop.DBus.Properties", "Get", [Value::Atom(Atom::String(owner)), Value::Atom(Atom::String(property))]) if owner == STATUS => {
                // 画面は読むが、読み上げはしない。
                let enabled = match property.as_str() {
                    "IsEnabled" => true,
                    "ScreenReaderEnabled" => false,
                    _ => return Err(unhandled()),
                };
                vec![Value::Variant(Box::new(Value::Atom(Atom::Boolean(enabled))))]
            }
            _ => return Err(unhandled()),
        };
        if call.flags & NO_REPLY_EXPECTED == 0 {
            let reply_to = call.serial;
            self.send(Kind::Return { reply_to }, NO_REPLY_EXPECTED, call.sender.clone(), body)?;
        }
        Ok(())
    }

    /// 本物と同じに、登録したアプリに番号を付ける。
    fn number(&mut self, application: &Application) -> Result<(), Stopped> {
        let number = Value::Variant(Box::new(Value::Atom(Atom::Int32(self.numbered))));
        self.numbered = self.numbered.checked_add(1).ok_or_else(|| Stopped::Registry("アプリの番号が尽きた".to_owned()))?;
        let body = vec![string("org.a11y.atspi.Application"), string("Id"), number];
        self.call(application.name.as_str(), application.root.as_str(), "org.freedesktop.DBus.Properties", "Set", body).map(drop)
    }

    /// 呼び出して、返事を待つための番号を返す。
    pub(super) fn call(&mut self, destination: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Result<u32, Stopped> {
        let destination = BusName::new(destination).map_err(|_| unreadable(destination))?;
        let kind = Kind::Call {
            path: ObjectPath::new(path).map_err(|_| unreadable(path))?,
            interface: Some(Interface::new(interface).map_err(|_| unreadable(interface))?),
            member: Member::new(member).map_err(|_| unreadable(member))?,
        };
        self.send(kind, 0, Some(destination), body)
    }

    fn send(&mut self, kind: Kind, flags: u8, destination: Option<BusName>, body: Vec<Value>) -> Result<u32, Stopped> {
        self.serial = self.serial.checked_add(1).ok_or_else(|| Stopped::Registry("伝文の番号が尽きた".to_owned()))?;
        let message = Message { kind, flags, serial: self.serial, destination, sender: None, body };
        self.bus.send(self.registry, message)?.map_err(|closed| Stopped::Registry(format!("送れない伝文 {closed:?}")))?;
        Ok(self.serial)
    }
}
