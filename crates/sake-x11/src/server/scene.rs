//! 画面の木。
//!
//! 根の子で mapped なものが最上位のウィンドウ、その子孫が部品になる。X には部品の役割が無いので、ボタンの押下を選んだ子の
//! ウィンドウで文字が一つあり、名前が無いか名前が同じで、押したままの動きは選んでいないものをボタンとし (引きずりを受けるのは
//! 文字を選べる欄)、ほかの文字は描いた文字 (`drawn`) にする。

use sake_num::{Absent, OrAbsent as _};
use sake_geom::Point;
use sake_scene::{Element, Id, Kind, Reach, Scene, Text};

use super::id::WindowId;
use super::window::{Window, mask};
use super::{ROOT, Server};
use crate::atom::{STRING, WM_NAME};
use crate::region::Region;

/// ISO 8859-1 のバイトの並びの文字。
fn latin1(bytes: &[u8]) -> Text {
    let units: Vec<u16> = bytes.iter().copied().map(u16::from).collect();
    Text::new(&units)
}

impl Server {
    /// 今の画面の木。
    #[must_use]
    pub fn scene(&self) -> Scene {
        let children = self.windows.get(ROOT).map(|root| root.children.as_slice()).absent_default(Absent::NotFound);
        let mut windows = Vec::new();
        for &id in children.iter().rev() {
            if self.windows.viewable(id)
                && let Some(element) = self.element(id, true)
            {
                windows.push(element);
            }
        }
        Scene::new(windows)
    }

    /// 画面の点 `point` に見えている最上位のウィンドウ ([`Server::scene`] の木の根の番号)。どれも無ければ `None`。
    #[must_use]
    pub fn top_at(&self, point: sake_scene::Point) -> Option<Id> {
        let mut id = self.windows.at(Point { x: point.x, y: point.y });
        while let Some(parent) = self.windows.get(id)?.parent {
            if parent == ROOT {
                return Some(Id(id.0));
            }
            id = parent;
        }
        None
    }

    fn title(&self, window: &Window) -> Text {
        let utf8 = self.atoms.find(b"UTF8_STRING");
        let net = self.atoms.find(b"_NET_WM_NAME").and_then(|atom| window.properties.get(&atom));
        match net.filter(|property| Some(property.kind) == utf8) {
            Some(property) => {
                let units: Vec<u16> = String::from_utf8_lossy(&property.data).encode_utf16().collect();
                Text::new(&units)
            }
            None => match window.properties.get(&WM_NAME).filter(|property| property.kind == STRING) {
                Some(property) => latin1(&property.data),
                None => Text::default(),
            },
        }
    }

    /// 押したときに `id` かその子孫が受ける点。
    fn reach(&self, id: WindowId) -> Reach {
        let seen: Region = self.windows.visible(id);
        let Some(area) = self.windows.inner(id) else { return Reach::OffScreen };
        let centre = Point { x: area.left.midpoint(area.right), y: area.top.midpoint(area.bottom) };
        let points = std::iter::once(centre).chain(seen.rects().iter().map(|rect| Point { x: rect.left, y: rect.top }));
        if seen.is_empty() {
            let screen = self.windows.inner(ROOT).map(Region::new).absent_default(Absent::NotFound);
            return if screen.intersection(&Region::new(area)).is_empty() { Reach::OffScreen } else { Reach::Covered };
        }
        for point in points {
            if self.windows.at(point) == id {
                return Reach::At(sake_scene::Point { x: point.x, y: point.y });
            }
        }
        Reach::Covered
    }

    fn element(&self, id: WindowId, top: bool) -> Option<Element> {
        let window = self.windows.get(id)?;
        let pressed = window.selects(mask::BUTTON_PRESS);
        let mut name = self.title(window);
        let mut texts = window.written.clone();
        texts.sort_by_key(|written| (written.area.top, written.area.left));
        let kind = if top {
            Kind::Window
        } else if pressed && !window.selects(mask::DRAG) && texts.len() == 1 && texts.iter().all(|written| name.is_empty() || name == latin1(&written.text)) {
            name = texts.pop().map(|written| latin1(&written.text)).absent_default(Absent::Empty);
            Kind::Button { default: false }
        } else {
            Kind::Pane
        };
        let reach = if pressed { self.reach(id) } else { Reach::Inert };
        let mut children = Vec::new();
        for written in &texts {
            children.push(Element { id: Id(id.0), kind: Kind::Drawn, name: latin1(&written.text), reach: Reach::Inert, focused: false, menu: Vec::new(), children: Vec::new() });
        }
        for &child in &window.children {
            if self.windows.get(child).is_some_and(|window| window.mapped)
                && let Some(part) = self.element(child, false)
            {
                children.push(part);
            }
        }
        Some(Element { id: Id(id.0), kind, name, reach, focused: false, menu: Vec::new(), children })
    }
}
