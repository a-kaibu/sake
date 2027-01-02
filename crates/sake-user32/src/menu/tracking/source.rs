//! 追跡が読むメニューの項目と、ポップアップの並び。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::state;
use sake_num::{Absent, OrAbsent};
use sake_user32_core::popup::{self, Gutter, Layout, Row, mnemonic};
use sake_user32_core::track::{self, MenuId, Menus, Pick};

use super::API;
use crate::User;
use crate::cases::User32Case;
use crate::menu::font::MenuFont;
use crate::menu::item::{Item, MFS_CHECKED, MFS_DEFAULT, MFT_SEPARATOR};

/// user32 のメニューを追跡の決まりが読む形。
pub(super) struct Source<'a>(pub(super) &'a crate::menu::Menus);

impl Menus for Source<'_> {
    fn items(&self, menu: MenuId) -> Vec<track::Item> {
        let Some(menu) = self.0.get(menu.0) else { return Vec::new() };
        menu.items.iter().map(tracked_item).collect()
    }
}

fn tracked_item(item: &Item) -> track::Item {
    let pick = match item.sub {
        _ if item.kind.has(MFT_SEPARATOR) => Pick::Separator,
        Some(sub) => Pick::Popup(MenuId(sub)),
        None => Pick::Command(item.id),
    };
    track::Item { pick, state: popup::select_state(item.state.bits()), mnemonic: item.text.as_deref().and_then(mnemonic) }
}

/// メニュー `menu` のポップアップの並び。
///
/// # 契約
/// - 拒む: メニューでないハンドル、大きさを測っていない項目 (絵・持ち主が描くもの・改段・丸の印・印・既定の項目)、幅を測っていない文字
pub(crate) fn popup_layout(user: &User, pages: sake::run::CodePage, menu: MenuId) -> Result<Layout, End> {
    let items = &user.menus.get(menu.0).ok_or(state("追跡するメニューが無い"))?.items;
    let font = MenuFont::of(pages);
    let mut rows = Vec::with_capacity(items.len());
    for item in items {
        if item.kind.has(MFT_SEPARATOR) {
            rows.push(Row::Separator);
            continue;
        }
        if item.kind.bits() != 0 || item.state.has(MFS_CHECKED | MFS_DEFAULT) || item.bitmap != 0 || item.picture {
            return Err(unsupported(API, User32Case::UnmeasuredPopupItem));
        }
        let text = item.text.as_deref().ok_or(unsupported(API, User32Case::UnmeasuredPopupItem))?;
        let mut parts = text.split(|unit| *unit == u16::from(b'\t'));
        let name = font.text_width(parts.next().absent(Absent::Empty, &[]))?;
        let accelerator = match parts.next() {
            Some(accelerator) => Some(font.text_width(accelerator)?),
            None => None,
        };
        rows.push(Row::Entry { name, accelerator });
    }
    popup::layout(&rows, Gutter::Plain).ok_or(state("ポップアップの大きさが座標に収まらない"))
}
