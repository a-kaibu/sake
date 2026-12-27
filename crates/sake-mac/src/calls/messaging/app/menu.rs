//! `NSMenu`・`NSMenuItem` の呼び出しと、項目の有効を決める問い。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::{Class, MenuMethod};
use sake_mac_core::appkit::menus::{Item, Menu, Place};
use sake_mac_core::appkit::views::Refused;
use sake_num::{Absent, OrAbsent as _, len64};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::super::Messaging;
use super::{App, Message, SELECTOR_MOST, app, argument, receiver, send};
use crate::calls::{Service, Stop};
use crate::end;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `method` を行い、答えを RAX に置く。
    pub(super) fn menu_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: MenuMethod) -> Result<(), Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let answer = match method {
            MenuMethod::Init | MenuMethod::InitTitled => {
                let title = if method == MenuMethod::Init { Vec::new() } else { self.units(messaging, value)? };
                app(messaging)?.screen.menus.menus.insert(this, Menu { title, items: Vec::new() });
                this
            }
            MenuMethod::Title => {
                let title = Self::menu(messaging, this)?.title.clone();
                self.made(messaging, title)?
            }
            MenuMethod::Add => {
                if !app(messaging)?.screen.menus.add(Place { menu: this, item: value }) {
                    return Err(argument());
                }
                messaging.objects.retain(value);
                0
            }
            MenuMethod::Items => {
                let items = Self::menu(messaging, this)?.items.clone();
                let array = self.instance(messaging, Class::Array)?;
                app(messaging)?.arrays.insert(array, items);
                array
            }
            MenuMethod::Count => len64(Self::menu(messaging, this)?.items.len()),
            MenuMethod::Autoenables => {
                Self::menu(messaging, this)?;
                1
            }
            MenuMethod::Update => {
                for item in Self::menu(messaging, this)?.items.clone() {
                    let enabled = self.answered_item(messaging, item)?;
                    Self::item(messaging, item)?.enabled = enabled;
                }
                0
            }
            MenuMethod::ItemInit => {
                app(messaging)?.screen.place_item(this, false);
                this
            }
            MenuMethod::ItemInitTitled => {
                // (RDX が題、R10 が動作、R8 がキー)
                let title = self.units(messaging, value)?;
                let key = self.units(messaging, cpu.reg(Reg::R8))?;
                app(messaging)?.screen.place_item(this, false);
                let item = Self::item(messaging, this)?;
                (item.title, item.key, item.action) = (title, key, cpu.reg(Reg::R10));
                this
            }
            MenuMethod::Separator => {
                if this != app(messaging)?.class(Class::MenuItem)? {
                    return Err(receiver());
                }
                let at = self.instance(messaging, Class::MenuItem)?;
                app(messaging)?.screen.place_item(at, true);
                at
            }
            MenuMethod::ItemTitle => {
                let title = Self::item(messaging, this)?.title.clone();
                self.made(messaging, title)?
            }
            MenuMethod::Key => {
                let key = Self::item(messaging, this)?.key.clone();
                self.made(messaging, key)?
            }
            MenuMethod::Mask => Self::item(messaging, this)?.mask,
            MenuMethod::SetMask => {
                Self::item(messaging, this)?.mask = value;
                0
            }
            MenuMethod::SetSubmenu => {
                // (下の一覧を外す形は測っていない)
                Self::menu(messaging, value)?;
                // (相手は下の一覧になる)
                let item = Self::item(messaging, this)?;
                (item.submenu, item.target) = (Some(value), value);
                messaging.objects.retain(value);
                0
            }
            MenuMethod::Submenu => Self::item(messaging, this)?.submenu.absent(Absent::NotFound, 0),
            MenuMethod::SetTarget => {
                Self::item(messaging, this)?.target = value;
                0
            }
            MenuMethod::Target => Self::item(messaging, this)?.target,
            MenuMethod::IsEnabled => u64::from(Self::item(messaging, this)?.enabled),
            MenuMethod::IsSeparator => u64::from(Self::item(messaging, this)?.separator),
            MenuMethod::IsHidden => {
                Self::item(messaging, this)?;
                0
            }
            MenuMethod::SetMain => {
                Self::menu(messaging, value)?;
                let name = messaging.program_units();
                let menus = &mut app(messaging)?.screen.menus;
                (menus.main, menus.application) = (value, name);
                messaging.objects.retain(value);
                0
            }
            MenuMethod::Main => app(messaging)?.screen.menus.main,
            // (サービス、ウィンドウ、ヘルプのメニューは、macOS が項目を足す先。足す項目は測っていないので、覚えるだけ)
            MenuMethod::Assign => {
                Self::menu(messaging, value)?;
                messaging.objects.retain(value);
                0
            }
            // (About の窓は測っていない)
            MenuMethod::About => return Err(unhandled_about()),
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// メニュー `at`。
    fn menu(messaging: &mut Messaging, at: u64) -> Result<&mut Menu, Stop> {
        app(messaging)?.screen.menus.menus.get_mut(&at).ok_or_else(receiver)
    }

    /// 項目 `at`。
    fn item(messaging: &mut Messaging, at: u64) -> Result<&mut Item, Stop> {
        app(messaging)?.screen.menus.items.get_mut(&at).ok_or_else(receiver)
    }

    /// 項目 `at` の動作を受けるもの: 相手があれば相手、無ければキーウィンドウの応答の連なり、`NSApp`、デリゲート。
    fn receiver_of(&mut self, messaging: &mut Messaging, at: u64) -> Result<Option<Message>, Stop> {
        let item = Self::item(messaging, at)?;
        let (action, target) = (item.action, item.target);
        if action == 0 {
            return Ok(None);
        }
        let name = self.string(action, SELECTOR_MOST)?;
        let state = app(messaging)?;
        let receivers = if target == 0 {
            let mut chain = state.screen.chain(at);
            chain.extend([state.page.shared, state.delegate]);
            chain
        } else {
            vec![target]
        };
        for receiver in receivers {
            if self.responds(messaging, receiver, &name)? {
                return Ok(Some(app(messaging)?.message(receiver, action, at)));
            }
        }
        Ok(None)
    }

    /// 項目 `at` が有効か。
    fn answered_item(&mut self, messaging: &mut Messaging, at: u64) -> Result<bool, Stop> {
        let answered = self.receiver_of(messaging, at)?.is_some();
        Ok(Self::item(messaging, at)?.validated(answered))
    }

    /// 全ての項目の、画面で選べるかを決め直す。
    pub(super) fn validate_menus(&mut self, messaging: &mut Messaging) -> Result<(), Stop> {
        let items: Vec<u64> = app(messaging)?.screen.menus.items.keys().copied().collect();
        for item in items {
            let usable = self.answered_item(messaging, item)?;
            Self::item(messaging, item)?.usable = usable;
        }
        Ok(())
    }

    /// `-[NSMenu performActionForItemAtIndex:]`: 有効な項目の動作を送る。
    pub(super) fn perform_item(&mut self, messaging: &mut Messaging, cpu: &mut Cpu) -> Result<(), Stop> {
        let (this, index) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let found = usize::try_from(index).ok().and_then(|index| Self::menu(messaging, this).ok()?.items.get(index).copied());
        let item = found.ok_or_else(argument)?;
        let enabled = self.answered_item(messaging, item)?;
        Self::item(messaging, item)?.enabled = enabled;
        // (下の一覧を持つ項目を実行する形は測っていない)
        if enabled && Self::item(messaging, item)?.submenu.is_some() {
            return Err(argument());
        }
        let message = if enabled { self.receiver_of(messaging, item)? } else { None };
        send(cpu, message);
        Ok(())
    }
}

impl App {
    /// 開いたメニューの `index` 番目の項目を押す。
    pub(in super::super) fn choose_menu(&mut self, index: u32) -> Result<(), Refused> {
        let pressed = self.screen.choose_menu(index)?;
        self.queue(pressed);
        Ok(())
    }
}

/// About の窓は作り方を測っていないので、名前を付けて止まる。
fn unhandled_about() -> Stop {
    super::unhandled(end::Messaging::Framework(end::Name::new(b"orderFrontStandardAboutPanel:")))
}
