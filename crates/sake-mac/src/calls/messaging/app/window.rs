//! `NSWindow` の呼び出しと、閉じてよいかの問い。

use sake_core::host::{Clock, Console};
use sake_mac_core::appkit::library::{Class, Window};
use sake_mac_core::appkit::views::{Content, Handing, Opening};
use sake_x64::{Cpu, Reg};
use super::super::Messaging;
use crate::calls::{Service, Stop};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::objc::Ancestor;
use sake_process::input::Input;
use sake_mac_core::appkit::views;
use super::{yes, receiver, argument, send, app};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `NSWindow` のメソッド。
    pub(super) fn window(&mut self, messaging: &mut Messaging, cpu: &Cpu, method: Window) -> Result<u64, Stop> {
        let (this, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        match method {
            Window::Init | Window::InitOnScreen => {
                // (画面は一つで、置く画面は nil かその画面)
                let screen = cpu.reg(Reg::R9);
                if method == Window::InitOnScreen && screen != 0 && app(messaging)?.main_screen != Some(screen) {
                    return Err(argument());
                }
                // (コードで窓を作るアプリは、`NSWindow` の下のクラスを作って `super` で初める)
                let isa = self.pointer(this)?;
                let window = app(messaging)?.class(Class::Window)?;
                if !messaging.runtime.inherits(isa, Ancestor(window)) {
                    return Err(receiver());
                }
                // (中身の部品は窓が持つので、自動解放しない)
                let content = self.instance(messaging, Class::View)?;
                messaging.objects.retain(content);
                app(messaging)?.screen.open(Opening { window: this, content, style: value });
                Ok(this)
            }
            Window::ContentView => Ok(Self::shown(messaging, this)?.content),
            Window::Title => {
                let title = Self::shown(messaging, this)?.title.clone();
                self.made(messaging, title)
            }
            Window::SetTitle => {
                let title = self.units(messaging, value)?;
                Self::shown(messaging, this)?.title = title;
                Ok(0)
            }
            Window::OrderFront => {
                Self::hold(messaging, this)?;
                app(messaging)?.screen.order_front(this);
                Ok(0)
            }
            Window::IsVisible => Ok(u64::from(Self::shown(messaging, this)?.visible)),
            Window::Close => {
                Self::close(messaging, this)?;
                Ok(0)
            }
            Window::Center => {
                // (窓の位置を読むメソッドは無く、画面の木にも位置は無いので、中央に置いて変わるものは無い)
                Self::shown(messaging, this)?;
                Ok(0)
            }
            Window::SetIsVisible => {
                Self::shown(messaging, this)?;
                // (隠すほうは測っていない)
                if !yes(value) {
                    return Err(argument());
                }
                Self::hold(messaging, this)?;
                app(messaging)?.screen.show(this);
                Ok(0)
            }
            // (測ったのは `run` に入る前のアプリで、主な窓にはならない)
            Window::MakeMain | Window::IsMain => {
                Self::shown(messaging, this)?;
                if app(messaging)?.lifecycle.ran() {
                    return Err(receiver());
                }
                Ok(0)
            }
            Window::SetContentView => {
                Self::shown(messaging, this)?;
                let old = app(messaging)?.screen.set_content(Content { window: this, view: value }).ok_or_else(argument)?;
                // (窓は中身の部品を持つ)
                messaging.objects.retain(value);
                messaging.objects.autorelease(old);
                Ok(0)
            }
            Window::Level => Ok(Self::shown(messaging, this)?.level.cast_unsigned()),
            Window::SetLevel => {
                Self::shown(messaging, this)?.level = value.cast_signed();
                Ok(0)
            }
            Window::CanBecomeKey => Ok(u64::from(Self::shown(messaging, this)?.keyable)),
            // (画面の木にも位置と大きさは無く、描くものも無いので、描き直しと枠の変更で変わるものは無い)
            Window::Display | Window::SetFrameAnimated => {
                Self::shown(messaging, this)?;
                Ok(0)
            }
            Window::MakeFirstResponder => {
                if !app(messaging)?.screen.respond(Handing { window: this, target: value }) {
                    return Err(receiver());
                }
                Ok(1)
            }
        }
    }

    /// 窓 `at` を閉じる。
    pub(super) fn close(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        Self::shown(messaging, at)?;
        // (答えのブロックの中の `close` は、付いているシートも外す。答えていないシートの付いた窓は測っていない)
        if app(messaging)?.screen.sheets.contains_key(&at) {
            if app(messaging)?.answering.is_none_or(|answering| answering.window != at) {
                return Err(argument());
            }
            Self::end_sheet(messaging, at)?;
        }
        let held = std::mem::take(&mut Self::shown(messaging, at)?.held);
        if held {
            messaging.objects.autorelease(at);
        }
        let state = app(messaging)?;
        if state.screen.close(at) {
            state.lifecycle.closed_last_window();
        }
        Ok(())
    }

    /// 画面に出す窓 `at` を持つ。出ている窓を `release` しても解放しないのは macOS の記録
    /// (`guest/mac/golden/appkit-screen-cover.stdout`)。
    fn hold(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        let window = Self::shown(messaging, at)?;
        if !window.held {
            window.held = true;
            messaging.objects.retain(at);
        }
        Ok(())
    }

    /// `performClose:`: 窓が `windowShouldClose:` を受けるなら送り、受けないなら閉じる。
    pub(super) fn ask_close(&mut self, messaging: &mut Messaging, cpu: &mut Cpu) -> Result<(), Stop> {
        let this = cpu.reg(Reg::Rdi);
        let window = Self::shown(messaging, this)?;
        // (出ていない窓と、閉じるボタンの無い窓は測っていない)
        if !window.visible || !window.closable {
            return Err(receiver());
        }
        let name = b"windowShouldClose:";
        // (シートの付いた窓は `performClose:` で閉じない。閉じてよいかを聞く形は測っていない)
        if app(messaging)?.screen.sheets.contains_key(&this) {
            if self.responds(messaging, this, name)? {
                return Err(argument());
            }
            send(cpu, None);
            return Ok(());
        }
        if self.responds(messaging, this, name)? {
            let selector = app(messaging)?.page.should_close;
            send(cpu, Some(app(messaging)?.message(this, selector, this)));
        } else {
            Self::close(messaging, this)?;
            send(cpu, None);
        }
        Ok(())
    }

    /// 窓 `at`。
    pub(super) fn shown(messaging: &mut Messaging, at: u64) -> Result<&mut views::Window, Stop> {
        app(messaging)?.screen.windows.get_mut(&at).ok_or_else(receiver)
    }
}
