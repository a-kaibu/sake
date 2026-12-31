//! 根の `NSIBObjectData` から画面を組む。知らないクラスの物は [`Unread::Class`] で失敗する。

use crate::archive::{Archive, Reference};
use crate::interface::{Connection, Interface, Item};
use crate::value::Node;

mod menus;
mod views;

/// 画面を組めない理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// 番号の指す物が無い。
    Dangling,
    /// 欄が無いか、型が違う。
    Field(String),
    /// このクラスの物の作り方を知らない。
    Class(String),
    /// 位置と大きさの文字列が読めない。
    Frame(String),
    /// 部品やメニューが自分の中に入っている。
    Cycle,
}

fn name(node: Node<'_>) -> String {
    String::from_utf8_lossy(node.class()).into_owned()
}

/// たどっている途中の物。同じ物に二度入れば輪。
#[derive(Default)]
struct Path(Vec<Reference>);

impl Path {
    fn enter(&mut self, id: Reference) -> Result<(), Unread> {
        if self.0.contains(&id) {
            return Err(Unread::Cycle);
        }
        self.0.push(id);
        Ok(())
    }

    fn leave(&mut self) {
        self.0.pop();
    }
}

fn connection(node: Node<'_>) -> Result<Connection, Unread> {
    let source = node.required(b"NSSource")?.id;
    let label = node.required(b"NSLabel")?.text()?;
    match node.class() {
        b"NSNibOutletConnector" => {
            let destination = node.required(b"NSDestination")?.id;
            Ok(Connection::Outlet { source, destination, name: label })
        }
        b"NSNibControlConnector" => {
            let target = node.child(b"NSDestination")?.map(|target| target.id);
            Ok(Connection::Action { control: source, target, action: label })
        }
        _ => Err(Unread::Class(name(node))),
    }
}

impl Interface {
    /// 読んだ nib の画面を組む。
    pub fn read(archive: &Archive) -> Result<Self, Unread> {
        let data = Node::of(archive, Reference(0))?.required(b"IB.objectdata")?;
        let root = data.required(b"NSRoot")?;
        let owner_class = root.string(b"NSClassName")?;
        let visible: Vec<Reference> = data.list(b"NSVisibleWindows")?.iter().map(|window| window.id).collect();
        let objects = data.list(b"NSObjectsKeys")?;
        let parents = data.list(b"NSObjectsValues")?;
        if objects.len() != parents.len() {
            return Err(Unread::Field("NSObjectsValues".to_owned()));
        }
        let mut application = None;
        let mut items = Vec::new();
        for (object, parent) in objects.into_iter().zip(parents) {
            // 持ち主の子だけがここで作る物。部品と下のメニューは親の中でたどる。
            if parent.id != root.id || object.id == root.id {
                continue;
            }
            match object.class() {
                b"NSCustomObject" => {
                    let class = object.string(b"NSClassName")?;
                    if class == "NSApplication" {
                        application = Some(object.id);
                    } else {
                        items.push(Item::Custom { id: object.id, class });
                    }
                }
                // 自分のクラスの物。元が `NSObject` なら `-init` で作る (部品の下のクラスは作り方が違う)。
                b"NSClassSwapper" => {
                    if object.string(b"NSOriginalClassName")? != "NSObject" {
                        return Err(Unread::Class(object.string(b"NSOriginalClassName")?));
                    }
                    items.push(Item::Custom { id: object.id, class: object.string(b"NSClassName")? });
                }
                b"NSWindowTemplate" => items.push(Item::Window(views::window(object, &visible)?)),
                b"NSMenu" => items.push(Item::Menu(menus::menu(object, &mut Path::default())?)),
                _ => return Err(Unread::Class(name(object))),
            }
        }
        let mut connections = Vec::new();
        for node in data.list(b"NSConnections")? {
            connections.push(connection(node)?);
        }
        Ok(Self { owner: root.id, owner_class, application, items, connections })
    }
}
