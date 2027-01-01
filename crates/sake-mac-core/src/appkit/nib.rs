//! nib の画面 ([`sake_nib::Interface`]) を、窓と部品とメニューの状態にする。
//!
//! ゲストのオブジェクトは呼ぶ側が作る。[`needs`] が作る物の並びを答え、呼ぶ側はそれぞれの番地を
//! [`Placed`] に書いて [`Screen::load`] を呼ぶ。接続 (`outlet` を入れる、動作を結ぶ) は、ゲストの
//! メッセージとセレクタが要るので呼ぶ側が行い、動作は [`Screen::connect`] で結ぶ。

pub mod keyed;

use sake_num::{Absent, OrAbsent as _};
use sake_nib::{Interface, Item, Kind as NibKind, Menu as NibMenu, Reference, Style as NibStyle, View as NibView};
use sake_ordered::BTreeMap;

use super::menus::{Menu, Place};
use super::views::{Action, Caret, Child, Ink, Kind, Look, Opening, Screen, Style, Target, Toggle, Wiring};

#[cfg(test)]
mod tests;

/// 作る物のクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// `NSWindow`。
    Window,
    /// `NSView`。
    View,
    /// `NSButton`。
    Button,
    /// `NSTextField`。
    Field,
    /// `NSMenu`。
    Menu,
    /// `NSMenuItem`。
    Item,
}

/// nib の中の番号から、作ったオブジェクトの番地。
#[derive(Clone, Debug, Default)]
pub struct Placed(pub BTreeMap<u32, u64>);

/// 画面にできない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unplaced {
    /// その番号のオブジェクトの番地が無い。
    Address(Reference),
    /// 使えない部品は、押せない状態をまだ測っていない。
    Disabled(Reference),
    /// 同じオブジェクトが二つの所にある。
    Twice(Reference),
}

impl Placed {
    fn at(&self, id: Reference) -> Result<u64, Unplaced> {
        match self.0.get(&id.0) {
            Some(&at) => Ok(at),
            None => Err(Unplaced::Address(id)),
        }
    }
}

fn view_needs(view: &NibView, needs: &mut Vec<(Reference, Need)>) {
    let need = match view.kind {
        NibKind::Plain => Need::View,
        NibKind::Button { .. } => Need::Button,
        NibKind::TextField { .. } => Need::Field,
    };
    needs.push((view.id, need));
    for child in &view.children {
        view_needs(child, needs);
    }
}

fn menu_needs(menu: &NibMenu, needs: &mut Vec<(Reference, Need)>) {
    needs.push((menu.id, Need::Menu));
    for item in &menu.items {
        needs.push((item.id, Need::Item));
        if let Some(submenu) = &item.submenu {
            menu_needs(submenu, needs);
        }
    }
}

/// 窓・部品・メニュー・項目のうち、作る物を親から先の順に。`Custom` の物は、クラスの名前で呼ぶ側が作る。
#[must_use]
pub fn needs(interface: &Interface) -> Vec<(Reference, Need)> {
    let mut needs = Vec::new();
    for item in &interface.items {
        match item {
            Item::Window(window) => {
                needs.push((window.id, Need::Window));
                view_needs(&window.content, &mut needs);
            }
            Item::Menu(menu) => menu_needs(menu, &mut needs),
            Item::Custom { .. } => {}
        }
    }
    needs
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn state(kind: &NibKind) -> Kind {
    match kind {
        NibKind::Plain => Kind::View,
        NibKind::Button { title, style, on, bezel } => {
            let look = match style {
                NibStyle::Push => Look::Push,
                NibStyle::Check => Look::CheckBox,
                NibStyle::Radio => Look::Radio,
            };
            Kind::Button { title: units(title), wiring: Wiring::default(), bezel: *bezel, toggle: Toggle::Two(*on), look }
        }
        NibKind::TextField { text, editable, selectable, bordered, bezeled, background } => {
            let style = Style { editable: *editable, kept: *selectable && !*editable, bezeled: *bezeled || *bordered, background: *background };
            Kind::Field { value: units(text), caret: Caret::End, style, ink: Ink::default() }
        }
    }
}

/// 束の中で nib を探す道の候補。`program` は実行ファイルの道。`.app` の中の実行ファイル (`…/Contents/MacOS/名前`) は
/// `…/Contents/Resources`、他は実行ファイルのディレクトリで、そこ、`Base.lproj`、`en.lproj` の順。
///
/// # 契約
/// - 後: どれも同じ名前の `.nib` で、`name` に付いた `.nib` は重ねない @test(sake-mac-core appkit::nib::tests::a_nib_is_looked_for_in_the_bundle)
#[must_use]
pub fn places(program: Program<'_>, name: &str) -> [Vec<u8>; 3] {
    let directory = match program.0.iter().rposition(|byte| *byte == b'/') {
        Some(at) => program.0.get(..at).absent(Absent::PastEnd, b".".as_slice()),
        None => b".".as_slice(),
    };
    let resources = match directory.strip_suffix(b"/Contents/MacOS") {
        Some(app) => [app, b"/Contents/Resources"].concat(),
        None => directory.to_vec(),
    };
    let stem = name.strip_suffix(".nib").absent(Absent::NotFound, name);
    [&b"/"[..], b"/Base.lproj/", b"/en.lproj/"].map(|folder| [resources.as_slice(), folder, stem.as_bytes(), b".nib"].concat())
}

/// 実行ファイルの道。
#[derive(Clone, Copy, Debug)]
pub struct Program<'a>(pub &'a [u8]);

impl Screen {
    fn load_view(&mut self, view: &NibView, placed: &Placed) -> Result<u64, Unplaced> {
        if !view.enabled {
            return Err(Unplaced::Disabled(view.id));
        }
        let at = placed.at(view.id)?;
        if self.views.contains_key(&at) {
            return Err(Unplaced::Twice(view.id));
        }
        self.place(at, state(&view.kind));
        for child in &view.children {
            let child_at = self.load_view(child, placed)?;
            if !self.add(Child { parent: at, child: child_at }) {
                return Err(Unplaced::Twice(child.id));
            }
        }
        Ok(at)
    }

    fn load_menu(&mut self, menu: &NibMenu, placed: &Placed) -> Result<u64, Unplaced> {
        let at = placed.at(menu.id)?;
        if self.menus.menus.contains_key(&at) {
            return Err(Unplaced::Twice(menu.id));
        }
        self.menus.menus.insert(at, Menu { title: units(&menu.title), items: Vec::new() });
        for item in &menu.items {
            let item_at = placed.at(item.id)?;
            let submenu = match &item.submenu {
                Some(submenu) => Some(self.load_menu(submenu, placed)?),
                None => None,
            };
            self.place_item(item_at, item.separator);
            if let Some(held) = self.menus.items.get_mut(&item_at) {
                held.title = units(&item.title);
                held.key = units(&item.key);
                held.mask = item.modifiers;
                (held.enabled, held.usable) = (item.enabled, item.enabled);
                held.submenu = submenu;
            }
            if !self.menus.add(Place { menu: at, item: item_at }) {
                return Err(Unplaced::Twice(item.id));
            }
        }
        if menu.main {
            self.menus.main = at;
        }
        Ok(at)
    }

    /// 窓とメニューを置く。窓は出さない (出すのは `awakeFromNib` の後)。
    ///
    /// # 契約
    /// - 拒む: 番地の無い物、使えない部品、二つの所にある物
    /// - 後: 窓は出ていない @test(sake-mac-core appkit::nib::tests::the_recorded_interface_becomes_the_screen)
    pub fn load(&mut self, interface: &Interface, placed: &Placed) -> Result<(), Unplaced> {
        for item in &interface.items {
            match item {
                Item::Window(window) => {
                    let at = placed.at(window.id)?;
                    let content = placed.at(window.content.id)?;
                    if self.windows.contains_key(&at) || self.views.contains_key(&content) {
                        return Err(Unplaced::Twice(window.id));
                    }
                    self.open(Opening { window: at, content, style: window.style });
                    if let Some(held) = self.windows.get_mut(&at) {
                        held.title = units(&window.title);
                    }
                    // (中身の部品は `open` が置くので、その下だけを置く)
                    for child in &window.content.children {
                        let child_at = self.load_view(child, placed)?;
                        if !self.add(Child { parent: content, child: child_at }) {
                            return Err(Unplaced::Twice(child.id));
                        }
                    }
                }
                Item::Menu(menu) => {
                    self.load_menu(menu, placed)?;
                }
                Item::Custom { .. } => {}
            }
        }
        Ok(())
    }

    /// 番地 `control` のボタンか項目に、押したら `target` へ `action` を送ると決める。どちらでもなければ `false`。
    ///
    /// # 契約
    /// - 後: 押すとその相手へ送る @test(sake-mac-core appkit::nib::tests::the_recorded_interface_becomes_the_screen)
    pub fn connect(&mut self, control: u64, target: Target, action: Action) -> bool {
        if let Some(item) = self.menus.items.get_mut(&control) {
            (item.target, item.action) = (target.0, action.0);
            return true;
        }
        match self.views.get_mut(&control).map(|view| &mut view.kind) {
            Some(Kind::Button { wiring, .. }) => {
                *wiring = Wiring { target: target.0, action: action.0 };
                true
            }
            _ => false,
        }
    }
}
