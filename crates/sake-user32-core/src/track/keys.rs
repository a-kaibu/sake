//! キーと文字を受けたとき。

use super::items::{Way, matching, neighbour, system_flag};
use super::walk::Below;
use super::{Effect, Hand, Item, Key, Level, Menus, Pick, Root, Slot, Track, Unmeasured};
use super::{OFF, POPUP};

impl Track {
    pub(super) fn key(&mut self, key: Key, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        let Some((depth, level, selected)) = self.deepest(menus) else {
            return self.bar_key(key, menus, out);
        };
        match key {
            Key::Up | Key::Down => {
                let way = if key == Key::Down { Way::Next } else { Way::Previous };
                if let Some(next) = neighbour(&menus.items(level.menu), level.selected, way) {
                    self.choose(depth, next, Hand::Keys, menus, out);
                }
            }
            Key::Right => match selected {
                Some((position, item @ Item { pick: Pick::Popup(_), .. })) if item.state & OFF == 0 => {
                    self.activate(position, item, level.system, out);
                }
                _ => self.side(Way::Next, menus, out),
            },
            Key::Left if depth > 0 => self.back(menus, out),
            Key::Left => self.side(Way::Previous, menus, out),
            Key::Enter => {
                let done = match selected {
                    Some((position, item)) => self.activate(position, item, level.system, out),
                    None => false,
                };
                if !done {
                    self.close(None, out);
                }
            }
            Key::Escape => match (depth, self.root) {
                (0, Root::Popup { .. }) => self.close(None, out),
                _ => self.back(menus, out),
            },
        }
        Ok(())
    }

    pub(super) fn bar_key(&mut self, key: Key, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        match key {
            Key::Left => self.side(Way::Previous, menus, out),
            Key::Right => self.side(Way::Next, menus, out),
            Key::Escape => self.close(None, out),
            Key::Up | Key::Down | Key::Enter => {
                let Some(slot) = self.bar else {
                    return Ok(());
                };
                let Some((_, position, Item { pick: Pick::Popup(sub), .. })) = self.slot_item(slot, menus) else {
                    return Err(Unmeasured::KeyOnBarCommand);
                };
                let system = slot == Slot::System;
                self.open_sub(sub, if system { 0 } else { position }, system, out);
                out.push(Effect::SelectFirst);
            }
        }
        Ok(())
    }

    pub(super) fn character(&mut self, character: u16, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        match self.deepest(menus) {
            Some((depth, level, _)) => self.entry_character(depth, level, character, menus, out),
            None => self.bar_character(character, menus, out),
        }
    }

    /// 開いたメニューの項目の文字。
    pub(super) fn entry_character(&mut self, depth: usize, level: Level, character: u16, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        let found = matching(&menus.items(level.menu), character);
        if found.len() > 1 {
            return Err(Unmeasured::SharedMnemonic);
        }
        let Some((position, item)) = found.first().copied() else {
            let flags = POPUP | system_flag(level.system);
            out.push(Effect::MenuChar { param: (flags << 16) | u32::from(character), menu: level.menu });
            return Ok(());
        };
        if item.state & OFF != 0 {
            return Err(Unmeasured::DisabledMnemonic);
        }
        self.choose(depth, position, Hand::Keys, menus, out);
        self.activate(position, item, level.system, out);
        Ok(())
    }

    /// 行だけを選んでいるときの文字。
    pub(super) fn bar_character(&mut self, character: u16, menus: &impl Menus, out: &mut Vec<Effect>) -> Result<(), Unmeasured> {
        let Root::Bar { bar, .. } = self.root else {
            return Ok(());
        };
        let found = matching(&menus.items(bar), character);
        if found.len() > 1 {
            return Err(Unmeasured::SharedMnemonic);
        }
        let Some((position, item)) = found.first().copied() else {
            out.push(Effect::MenuChar { param: u32::from(character), menu: bar });
            self.close(None, out);
            return Ok(());
        };
        match item.pick {
            Pick::Popup(_) => self.go(Slot::Item(position), Hand::Keys, Below::Open, menus, out),
            Pick::Command(_) | Pick::Separator => return Err(Unmeasured::KeyOnBarCommand),
        }
        Ok(())
    }
}
