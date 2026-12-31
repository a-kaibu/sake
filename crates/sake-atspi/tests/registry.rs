//! GTK のアプリが起動の時にアクセシビリティのバスで送る並び (本物の at-spi-bus-launcher と at-spi2-registryd で記録した順) を送り、
//! 届く伝文を確かめる。

#[cfg(test)]
mod startup {
    use sake_atspi::{Accessibility, Application};
    use sake_dbus::Endian;
    use sake_dbus::bus::Peer;
    use sake_dbus::message::{self, Kind, Message};
    use sake_dbus::names::{BusName, Interface, Member, ObjectPath};
    use sake_dbus::signature::text;
    use sake_dbus::value::{Atom, Value};

    const ROOT: &str = "/org/a11y/atspi/accessible/root";

    fn string(value: &str) -> Value {
        Value::Atom(Atom::String(value.to_owned()))
    }

    fn object(value: &str) -> Value {
        Value::Atom(Atom::ObjectPath(ObjectPath::new(value).unwrap()))
    }

    fn call(serial: u32, destination: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
        let kind = Kind::Call { path: ObjectPath::new(path).unwrap(), interface: Some(Interface::new(interface).unwrap()), member: Member::new(member).unwrap() };
        Message { kind, flags: 0, serial, destination: Some(BusName::new(destination).unwrap()), sender: None, body }
    }

    fn send(found: &mut Accessibility, peer: Peer, message: &Message) {
        found.receive(peer, &message.encode(Endian::Little).unwrap()).unwrap().unwrap();
    }

    fn taken(found: &mut Accessibility, peer: Peer) -> Vec<Message> {
        message::decode_all(&found.take(peer)).unwrap()
    }

    /// 認証と `Hello` を済ませた接続。
    fn joined(found: &mut Accessibility) -> Peer {
        let peer = found.connect();
        found.receive(peer, b"\0AUTH EXTERNAL 31303030\r\nBEGIN\r\n").unwrap().unwrap();
        found.take(peer);
        send(found, peer, &call(1, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", Vec::new()));
        taken(found, peer);
        peer
    }

    fn reply(messages: &[Message], to: u32) -> &Message {
        messages.iter().find(|message| matches!(message.kind, Kind::Return { reply_to } if reply_to == to)).unwrap()
    }

    #[test]
    fn an_application_registers_as_it_does_with_the_real_registry() {
        let mut found = Accessibility::new(1000, 1, "unix:path=/bus").unwrap();
        let app = joined(&mut found);
        // 登録先は `:1.0`、アプリは `:1.1`。
        send(&mut found, app, &call(2, "org.a11y.atspi.Registry", ROOT, "org.a11y.atspi.Socket", "Embed", vec![Value::Struct(vec![string(":1.1"), object(ROOT)])]));
        let answers = taken(&mut found, app);
        let [set, embedded] = answers.as_slice() else { panic!("{answers:?}") };
        assert!(matches!(&set.kind, Kind::Call { member, .. } if member.as_str() == "Set"));
        assert_eq!(set.body, vec![string("org.a11y.atspi.Application"), string("Id"), Value::Variant(Box::new(Value::Atom(Atom::Int32(0))))]);
        assert_eq!(embedded.kind, Kind::Return { reply_to: 2 });
        assert_eq!(embedded.body, vec![Value::Struct(vec![string(":1.0"), object(ROOT)])]);
        assert_eq!(found.applications(), [Application { name: BusName::new(":1.1").unwrap(), root: ObjectPath::new(ROOT).unwrap() }]);
        // `Set` の返事。
        send(&mut found, app, &Message { kind: Kind::Return { reply_to: set.serial }, flags: 1, serial: 3, destination: set.sender.clone(), sender: None, body: Vec::new() });

        send(&mut found, app, &call(4, "org.a11y.atspi.Registry", "/org/a11y/atspi/registry", "org.a11y.atspi.Registry", "GetRegisteredEvents", Vec::new()));
        let listeners = ("/org/a11y/atspi/registry/deviceeventcontroller", "org.a11y.atspi.DeviceEventController", "GetKeystrokeListeners");
        send(&mut found, app, &call(5, "org.a11y.atspi.Registry", listeners.0, listeners.1, listeners.2, Vec::new()));
        send(&mut found, app, &call(6, "org.a11y.atspi.Registry", listeners.0, listeners.1, "GetDeviceEventListeners", Vec::new()));
        let answers = taken(&mut found, app);
        for (serial, signature) in [(4, "a(ss)"), (5, "a(souua(iisi)u(bbb))"), (6, "a(sou)")] {
            let body = &reply(&answers, serial).body;
            let kinds: Vec<_> = body.iter().map(Value::kind).collect();
            assert_eq!(text(&kinds), signature.as_bytes());
            assert!(matches!(body.as_slice(), [Value::Array(array)] if array.values().is_empty()));
        }

        found.disconnect(app).unwrap();
        assert_eq!(found.applications(), []);
    }

    #[test]
    fn a_call_the_registry_does_not_handle_stops() {
        let mut found = Accessibility::new(1000, 1, "unix:path=/bus").unwrap();
        let app = joined(&mut found);
        let unknown = call(2, "org.a11y.atspi.Registry", ROOT, "org.a11y.atspi.Socket", "Embedded", vec![string("/")]);
        assert!(found.receive(app, &unknown.encode(Endian::Little).unwrap()).is_err());
    }

    /// Qt は部品の木を出す前に、セッションバスの `org.a11y.Bus` に性質と番地を聞く。
    #[test]
    fn the_session_bus_tells_qt_to_show_its_tree() {
        let mut found = Accessibility::new(1000, 1, "unix:path=/bus").unwrap();
        let app = joined(&mut found);
        send(&mut found, app, &call(2, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", vec![string("org.a11y.Bus")]));
        for (serial, property) in [(3, "IsEnabled"), (4, "ScreenReaderEnabled")] {
            send(&mut found, app, &call(serial, "org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties", "Get", vec![string("org.a11y.Status"), string(property)]));
        }
        send(&mut found, app, &call(5, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus", "GetAddress", Vec::new()));
        let answers = taken(&mut found, app);
        let answer = |value: bool| vec![Value::Variant(Box::new(Value::Atom(Atom::Boolean(value))))];
        assert_eq!(reply(&answers, 2).body, vec![Value::Atom(Atom::Boolean(true))]);
        assert_eq!(reply(&answers, 3).body, answer(true));
        assert_eq!(reply(&answers, 4).body, answer(false));
        assert_eq!(reply(&answers, 5).body, vec![string("unix:path=/bus")]);
    }
}
