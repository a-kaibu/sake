//! `NSTabView` と `NSTabViewItem` の呼び出し。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::{Class, TabMethod};
use sake_mac_core::appkit::views::{Kind, Placing};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{app, argument, receiver};
use crate::calls::{Messaging, Service, Stop};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `NSTabView` と `NSTabViewItem` のメソッド。
    pub(super) fn tab_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: TabMethod) -> Result<(), Stop> {
        let (this, value, fourth) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        let answer = match method {
            TabMethod::Insert => {
                let index = usize::try_from(fourth).map_err(|_| argument())?;
                self.insert_tab(messaging, this, Placing { item: value, index })?;
                0
            }
            TabMethod::Add => {
                let index = app(messaging)?.screen.tabs(this).ok_or_else(receiver)?.0.len();
                self.insert_tab(messaging, this, Placing { item: value, index })?;
                0
            }
            TabMethod::Count => sake_num::len64(app(messaging)?.screen.tabs(this).ok_or_else(receiver)?.0.len()),
            // (選ぶ項目が無いと nil)
            TabMethod::Selected => match app(messaging)?.screen.tabs(this).ok_or_else(receiver)?.1 {
                Some(item) => item,
                None => 0,
            },
            TabMethod::IndexOf => {
                let items = app(messaging)?.screen.tabs(this).ok_or_else(receiver)?.0;
                // (入っていない項目の番号は `NSNotFound`)
                match items.iter().position(|&item| item == value) {
                    Some(index) => sake_num::len64(index),
                    None => i64::MAX.cast_unsigned(),
                }
            }
            TabMethod::Select => {
                let index = usize::try_from(value).map_err(|_| argument())?;
                if !app(messaging)?.screen.select_tab(this, index) {
                    return Err(argument());
                }
                0
            }
            TabMethod::Label => {
                self.heading_object(messaging, this)?;
                let label = app(messaging)?.screen.tab_item(this).label.clone();
                self.made(messaging, label)?
            }
            TabMethod::SetLabel => {
                self.heading_object(messaging, this)?;
                let label = self.units(messaging, value)?;
                app(messaging)?.screen.tab_item(this).label = label;
                0
            }
            TabMethod::View => {
                self.heading_object(messaging, this)?;
                self.page(messaging, this)?
            }
            // (選んだ項目は `NSSelectedTab` (0)、ほかは `NSBackgroundTab` (1))
            TabMethod::State => {
                self.heading_object(messaging, this)?;
                let screen = &app(messaging)?.screen;
                u64::from(!screen.views.keys().any(|&at| screen.tabs(at).is_some_and(|(_, selected)| selected == Some(this))))
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `at` が `NSTabViewItem` のオブジェクトか。
    fn heading_object(&mut self, messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        let isa = self.pointer(at)?;
        if isa != app(messaging)?.class(Class::TabViewItem)? {
            return Err(receiver());
        }
        Ok(())
    }

    /// 項目 `item` の中身の部品。初めて要るときに作り、項目が持つ。
    fn page(&mut self, messaging: &mut Messaging, item: u64) -> Result<u64, Stop> {
        let view = app(messaging)?.screen.tab_item(item).view;
        if view != 0 {
            return Ok(view);
        }
        let view = self.owned(messaging, Class::View)?;
        let screen = &mut app(messaging)?.screen;
        screen.place(view, Kind::View);
        screen.tab_item(item).view = view;
        Ok(view)
    }

    /// 項目をタブに入れる。タブが項目を持つ。
    fn insert_tab(&mut self, messaging: &mut Messaging, tabs: u64, placing: Placing) -> Result<(), Stop> {
        self.heading_object(messaging, placing.item)?;
        self.page(messaging, placing.item)?;
        if !app(messaging)?.screen.insert_tab(tabs, placing) {
            return Err(argument());
        }
        messaging.objects.retain(placing.item);
        Ok(())
    }
}
