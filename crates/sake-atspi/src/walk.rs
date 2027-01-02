//! 登録したアプリの部品の木を読み、部品を操作する。呼び出しを送り、返事が届くたびに次を尋ねる。

use sake_dbus::names::{BusName, ObjectPath};
use sake_dbus::value::{Atom, Value};
use sake_ordered::BTreeMap;
use sake_scene::Id;

use super::scene::menu_item;
use super::registry::{reference, string};
use super::tree::{Extents, Node, States};
use super::{Accessibility, Stopped};

/// 一度に読む部品の数の上限。
const LIMIT: usize = 10_000;
/// 相手が居なくなった時にバスが返す誤り。
const GONE: [&str; 2] = ["org.freedesktop.DBus.Error.NoReply", "org.freedesktop.DBus.Error.ServiceUnknown"];
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const APPLICATION: &str = "org.a11y.atspi.Application";

/// 返事を待っている呼び出し。
#[derive(Clone, Copy, Debug)]
enum Question {
    Role(Id),
    Name(Id),
    State(Id),
    Interfaces(Id),
    Children(Id),
    Text(Id),
    Extents(Id),
    /// アプリの根の `ToolkitName` と `Version`。
    Toolkit(Id),
    Version(Id),
    /// 押すか、中身を置き換える。真偽の返事が偽なら、できなかった。
    Act(Id),
}

/// 部品の居場所。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    bus: BusName,
    path: ObjectPath,
}

#[derive(Debug, Default)]
pub(super) struct Walk {
    /// 部品の番号。読み直しても同じ部品は同じ番号になる。
    ids: BTreeMap<Place, Id>,
    places: BTreeMap<Id, Place>,
    waiting: BTreeMap<u32, Question>,
    /// 今の読みで読んだ部品。
    nodes: BTreeMap<Id, Node>,
    /// アプリの根の部品の番号。
    roots: Vec<Id>,
}

impl Walk {
    fn id(&mut self, place: Place) -> Result<Id, Stopped> {
        if let Some(&id) = self.ids.get(&place) {
            return Ok(id);
        }
        let number = u32::try_from(self.ids.len()).ok().and_then(|count| count.checked_add(1)).ok_or_else(|| Stopped::Registry("部品の番号が尽きた".to_owned()))?;
        self.ids.insert(place.clone(), Id(number));
        self.places.insert(Id(number), place);
        Ok(Id(number))
    }

    pub(super) fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.get(&id)
    }

    pub(super) fn roots(&self) -> &[Id] {
        &self.roots
    }
}

impl Accessibility {
    /// 登録している全てのアプリの部品の木を読み始める。[`Accessibility::busy`] が偽になれば読み終わり。
    pub fn read(&mut self) -> Result<(), Stopped> {
        self.walk.nodes = BTreeMap::new();
        self.walk.roots = Vec::new();
        self.walk.waiting = BTreeMap::new();
        for application in self.applications.clone() {
            let id = self.walk.id(Place { bus: application.name, path: application.root })?;
            self.walk.roots.push(id);
            self.visit(id)?;
            for (property, question) in [("ToolkitName", Question::Toolkit(id)), ("Version", Question::Version(id))] {
                self.ask(id, "org.freedesktop.DBus.Properties", "Get", vec![string(APPLICATION), string(property)], question)?;
            }
        }
        self.serve()
    }

    /// 返事を待っている呼び出しがある。
    #[must_use]
    pub const fn busy(&self) -> bool {
        !self.walk.waiting.is_empty()
    }

    /// 読んだ木の部品か。
    #[must_use]
    pub fn knows(&self, id: Id) -> bool {
        self.walk.nodes.contains_key(&id)
    }

    /// 部品の始めの動作 (ボタンなら押す) をする。
    pub fn press(&mut self, id: Id) -> Result<(), Stopped> {
        if !self.walk.node(id).is_some_and(|node| node.actions) {
            return Err(Stopped::Refused(id));
        }
        self.ask(id, "org.a11y.atspi.Action", "DoAction", vec![Value::Atom(Atom::Int32(0))], Question::Act(id))?;
        self.serve()
    }

    /// 欄の中身を `text` に置き換える。
    pub fn set_text(&mut self, id: Id, text: &str) -> Result<(), Stopped> {
        if !self.walk.node(id).is_some_and(|node| node.editable) {
            return Err(Stopped::Refused(id));
        }
        self.ask(id, "org.a11y.atspi.EditableText", "SetTextContents", vec![string(text)], Question::Act(id))?;
        self.serve()
    }

    fn visit(&mut self, id: Id) -> Result<(), Stopped> {
        if self.walk.nodes.contains_key(&id) {
            return Ok(());
        }
        if self.walk.nodes.len() >= LIMIT {
            return Err(Stopped::Registry(format!("部品が {LIMIT} 個を超える")));
        }
        self.walk.nodes.insert(id, Node::default());
        self.ask(id, ACCESSIBLE, "GetRole", Vec::new(), Question::Role(id))?;
        self.ask(id, "org.freedesktop.DBus.Properties", "Get", vec![string(ACCESSIBLE), string("Name")], Question::Name(id))?;
        self.ask(id, ACCESSIBLE, "GetState", Vec::new(), Question::State(id))?;
        self.ask(id, ACCESSIBLE, "GetInterfaces", Vec::new(), Question::Interfaces(id))?;
        self.ask(id, ACCESSIBLE, "GetChildren", Vec::new(), Question::Children(id))
    }

    fn ask(&mut self, id: Id, interface: &str, member: &str, body: Vec<Value>, question: Question) -> Result<(), Stopped> {
        let Some(place) = self.walk.places.get(&id).cloned() else { return Err(Stopped::Refused(id)) };
        let serial = self.call(place.bus.as_str(), place.path.as_str(), interface, member, body)?;
        self.walk.waiting.insert(serial, question);
        Ok(())
    }

    /// 呼び出しの返事。待っていない呼び出し (`Set` など) の返事は読み捨てる。
    pub(super) fn returned(&mut self, serial: u32, body: &[Value]) -> Result<(), Stopped> {
        let Some(question) = self.walk.waiting.remove(&serial) else { return Ok(()) };
        let unreadable = || Stopped::Registry(format!("読めない返事 {question:?} {body:?}"));
        match (question, body) {
            (Question::Role(id), [Value::Atom(Atom::Uint32(role))]) => self.edit(id, |node| node.role = *role),
            (Question::Name(id), [Value::Variant(name)]) => {
                let Value::Atom(Atom::String(name)) = name.as_ref() else { return Err(unreadable()) };
                self.edit(id, |node| node.name.clone_from(name));
            }
            (Question::Toolkit(id), [Value::Variant(value)]) => {
                let Value::Atom(Atom::String(value)) = value.as_ref() else { return Err(unreadable()) };
                self.edit(id, |node| node.toolkit.clone_from(value));
            }
            (Question::Version(id), [Value::Variant(value)]) => {
                let Value::Atom(Atom::String(value)) = value.as_ref() else { return Err(unreadable()) };
                self.edit(id, |node| node.version.clone_from(value));
            }
            (Question::State(id), [Value::Array(words)]) => {
                let [Value::Atom(Atom::Uint32(low)), Value::Atom(Atom::Uint32(high))] = words.values() else { return Err(unreadable()) };
                self.edit(id, |node| node.states = States(u64::from(*high) << 32 | u64::from(*low)));
            }
            (Question::Interfaces(id), [Value::Array(names)]) => {
                let has = |wanted: &str| names.values().iter().any(|name| matches!(name, Value::Atom(Atom::String(name)) if name == wanted));
                let (actions, editable, text) = (has("org.a11y.atspi.Action"), has("org.a11y.atspi.EditableText"), has("org.a11y.atspi.Text"));
                self.edit(id, |node| (node.actions, node.editable) = (actions, editable));
                // 欄は、押す時に本物のポインタで中央を押す (キー入力の行き先が決まる)。メニューの項目も点で押す
                // ([`menu_item`])。役割の返事は、この返事より先に届いている。
                if editable || self.walk.node(id).is_some_and(|node| menu_item(node.role)) {
                    let screen = vec![Value::Atom(Atom::Uint32(0))];
                    self.ask(id, "org.a11y.atspi.Component", "GetExtents", screen, Question::Extents(id))?;
                }
                if text {
                    let whole = vec![Value::Atom(Atom::Int32(0)), Value::Atom(Atom::Int32(-1))];
                    self.ask(id, "org.a11y.atspi.Text", "GetText", whole, Question::Text(id))?;
                }
            }
            (Question::Children(id), [Value::Array(children)]) => {
                for child in children.values() {
                    let (bus, path) = reference(child).ok_or_else(unreadable)?;
                    let bus = BusName::new(bus).map_err(|_| unreadable())?;
                    let found = self.walk.id(Place { bus, path: path.clone() })?;
                    self.edit(id, |node| node.children.push(found));
                    self.visit(found)?;
                }
            }
            (Question::Text(id), [Value::Atom(Atom::String(text))]) => self.edit(id, |node| node.text = Some(text.clone())),
            (Question::Extents(id), [Value::Struct(fields)]) => {
                let [Value::Atom(Atom::Int32(x)), Value::Atom(Atom::Int32(y)), Value::Atom(Atom::Int32(width)), Value::Atom(Atom::Int32(height))] = fields.as_slice() else { return Err(unreadable()) };
                let extents = Extents { x: *x, y: *y, width: *width, height: *height };
                self.edit(id, |node| node.extents = Some(extents));
            }
            (Question::Act(_), [Value::Atom(Atom::Boolean(true))] | []) => {}
            (Question::Act(id), [Value::Atom(Atom::Boolean(false))]) => return Err(Stopped::Refused(id)),
            _ => return Err(unreadable()),
        }
        Ok(())
    }

    /// 呼び出しの失敗。相手が居なくなったのなら、その部品はもう無い。
    pub(super) fn failed(&mut self, serial: u32, name: &str) -> Result<(), Stopped> {
        match self.walk.waiting.remove(&serial) {
            Some(_) if GONE.contains(&name) => Ok(()),
            question => Err(Stopped::Registry(format!("呼び出しの失敗 {name} {question:?}"))),
        }
    }

    fn edit(&mut self, id: Id, change: impl FnOnce(&mut Node)) {
        if let Some(node) = self.walk.nodes.get_mut(&id) {
            change(node);
        }
    }

}
