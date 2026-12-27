//! メニューを名前でたどる次の一手。
//!
//! 開いたメニューが無ければ行の項目をマウスで押し、開いていれば下向きの矢印で項目まで選んで Enter を押す。下の一覧のある項目も
//! Enter で開くので、マウスで指す時間に依らない。

use super::{Element, Id, Kind, MenuEntry, Point, Reach, Scene, Text};

/// 名前の項目を選ぶための次の一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuStep {
    /// 行の項目の点を押す。
    Click(Point),
    /// 点を持たない行の項目を、番号で名指して押す。
    Press(Id),
    /// 下向きの矢印を `downs` 回押してから Enter。
    Choose {
        /// 矢印の回数。
        downs: u32,
    },
}

/// 名前の項目を選べない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuMiss {
    /// 合う項目が無い。
    Nothing,
    /// 合う項目が二つ以上ある。
    Several,
    /// 項目が灰色。
    Disabled,
    /// 行の項目が隠れているか画面の外にある。
    Unreachable,
    /// 前の名前の項目がメニューを開かなかった。
    Closed,
}

/// 区切りを除いた項目の輪の上の移動。
#[derive(Clone, Copy, Debug)]
pub struct Ring {
    /// 選んでいる項目 (選んでいなければ `None`)。
    pub from: Option<u32>,
    /// 目当ての項目。
    pub to: u32,
    /// 項目の数。
    pub count: u32,
}

impl Ring {
    /// 下向きの矢印を何回押すと目当ての項目を選ぶか。番号が輪の外なら `None`。
    #[must_use]
    pub fn downs(self) -> Option<u32> {
        let Ring { from, to, count } = self;
        if to >= count {
            return None;
        }
        let Some(from) = from else { return to.checked_add(1) };
        if from >= count {
            return None;
        }
        match to.checked_sub(from) {
            Some(forward) => Some(forward),
            None => count.checked_sub(from)?.checked_add(to),
        }
    }
}

/// 一つだけの値。
fn only<T>(mut found: impl Iterator<Item = T>) -> Result<T, MenuMiss> {
    let first = found.next().ok_or(MenuMiss::Nothing)?;
    match found.next() {
        None => Ok(first),
        Some(_) => Err(MenuMiss::Several),
    }
}

/// 開いたメニュー `menu` の中の名前 `name` の項目を選ぶ一手。
fn choose(menu: &Element, name: &Text) -> Result<MenuStep, MenuMiss> {
    let (to, item) = only((0u32..).zip(&menu.children).filter(|pair| pair.1.name == *name))?;
    if item.reach == Reach::Disabled {
        return Err(MenuMiss::Disabled);
    }
    let from = (0u32..).zip(&menu.children).find(|pair| matches!(pair.1.kind, Kind::MenuItem { selected: true, .. })).map(|pair| pair.0);
    let count = match u32::try_from(menu.children.len()) {
        Ok(count) => count,
        Err(std::num::TryFromIntError { .. }) => return Err(MenuMiss::Nothing),
    };
    Ring { from, to, count }.downs().map(|downs| MenuStep::Choose { downs }).ok_or(MenuMiss::Nothing)
}

impl Scene {
    /// 名前 `name` のメニューの項目を選ぶ次の一手。開いたメニューがあればその中から、無ければウィンドウの行から探す。`opened` は
    /// 前の名前の項目を選んだ後で、行には戻らない。
    ///
    /// # Errors
    ///
    /// [`MenuMiss`]。
    pub fn menu_step(&self, name: &Text, opened: bool) -> Result<MenuStep, MenuMiss> {
        // 一番深いメニューは一番前にある。
        if let Some(menu) = self.elements().find(|element| element.kind == Kind::UndrawnMenu) {
            // (名指しで押す行は、一覧が開いていても押せて、そちらに開き直す)
            let switches = !opened && self.elements().flat_map(|element| &element.menu).any(|bar| bar.reach == Reach::Press && matches!(&bar.entry, MenuEntry::Item { name: found, .. } if found == name));
            match choose(menu, name) {
                Err(MenuMiss::Nothing) if switches => {}
                chosen => return chosen,
            }
        }
        if opened {
            return Err(MenuMiss::Closed);
        }
        let bar = self.elements().flat_map(|element| &element.menu);
        let (reach, command) = only(bar.filter_map(|bar| match &bar.entry {
            MenuEntry::Item { name: found, disabled, command, .. } if found == name => Some((if *disabled { Reach::Disabled } else { bar.reach }, *command)),
            MenuEntry::Item { .. } | MenuEntry::Separator => None,
        }))?;
        match reach {
            Reach::At(point) => Ok(MenuStep::Click(point)),
            Reach::Disabled => Err(MenuMiss::Disabled),
            Reach::Press => command.map(|command| MenuStep::Press(Id(command))).ok_or(MenuMiss::Unreachable),
            Reach::Covered | Reach::OffScreen | Reach::Inert => Err(MenuMiss::Unreachable),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{MenuStep, Ring};
    use crate::{BarEntry, Element, Id, Kind, MenuEntry, Point, Reach, Scene, Text};

    /// `from` から下へ一つずつ `presses` 回進んだ所。
    fn pressed(from: Option<u32>, presses: u32, count: u32) -> Option<u32> {
        (0..presses).fold(from, |at, _| Some(at.map_or(0, |at| at.checked_add(1).and_then(|next| next.checked_rem(count)).unwrap())))
    }

    fn element(kind: Kind, name: &str, reach: Reach, children: Vec<Element>) -> Element {
        Element { id: Id(1), kind, name: Text::from(name), reach, focused: false, menu: Vec::new(), children }
    }

    proptest! {
        /// 答えの回数だけ輪を一つずつ下へ進むと、目当ての項目に着く。輪の外の番号には答えない。
        #[test]
        fn the_presses_land_on_the_item(count in 1u32..40, from in proptest::option::of(0u32..48), to in 0u32..48) {
            let found = Ring { from, to, count }.downs();
            prop_assert_eq!(found.is_some(), to < count && from.is_none_or(|from| from < count));
            if let Some(presses) = found {
                prop_assert_eq!(pressed(from, presses, count), Some(to));
            }
        }

        /// 開いたメニューがあればその中の項目まで矢印で進み、無ければ行の項目を押す。前の項目がメニューを開かなければ行に戻らない。
        #[test]
        fn a_step_reaches_the_named_item(count in 1u32..12, selected in proptest::option::of(0u32..12), target in 0u32..12, x in 0i32..800, y in 0i32..600) {
            let selected = selected.filter(|at| *at < count);
            let target = target.checked_rem(count).unwrap();
            let items = (0..count).map(|at| element(Kind::MenuItem { checked: false, submenu: false, selected: selected == Some(at) }, &at.to_string(), Reach::At(Point { x, y }), Vec::new())).collect();
            let open = Scene::new(vec![element(Kind::UndrawnMenu, "", Reach::Inert, items)]);
            let name = Text::from(target.to_string().as_str());
            let Ok(MenuStep::Choose { downs }) = open.menu_step(&name, false) else { return Err(TestCaseError::fail("項目を選べない")) };
            prop_assert_eq!(pressed(selected, downs, count), Some(target));

            let mut window = element(Kind::Window, "App", Reach::Inert, Vec::new());
            let entry = MenuEntry::Item { name: name.clone(), shortcut: None, command: None, checked: false, disabled: false, items: Vec::new() };
            window.menu = vec![BarEntry { entry, reach: Reach::At(Point { x, y }) }];
            let closed = Scene::new(vec![window]);
            prop_assert_eq!(closed.menu_step(&name, false), Ok(MenuStep::Click(Point { x, y })));
            prop_assert!(closed.menu_step(&name, true).is_err());
        }
    }
}
