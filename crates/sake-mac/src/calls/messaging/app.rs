//! `NSApplication` のメソッド。次に知らせることは `sake_mac_core::appkit` が決め、デリゲートが受けるものだけを送らせる。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::library::{AppKit, Application};
use sake_mac_core::appkit::{Lifecycle, Notice};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use crate::end;

/// アプリの状態。
#[derive(Debug)]
pub(super) struct App {
    /// 一つだけのアプリのオブジェクトと、知らせのオブジェクト。
    shared: u64,
    note: u64,
    /// `NSApplication` のメタクラス。
    meta: u64,
    selectors: [(Notice, &'static [u8], u64); 3],
    /// デリゲート (無ければ 0)。
    delegate: u64,
    lifecycle: Lifecycle,
}

impl App {
    pub(super) const fn new(page: &AppKit) -> Self {
        let [application, _] = &page.classes;
        Self { shared: page.shared, note: page.note, meta: application.meta, selectors: page.selectors, delegate: 0, lifecycle: Lifecycle::new() }
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// デリゲートが `selector` を受けるか。
    fn responds(&mut self, messaging: &Messaging, delegate: u64, selector: &[u8]) -> Result<bool, Stop> {
        if delegate == 0 {
            return Ok(false);
        }
        let isa = self.pointer(delegate)?;
        Ok(messaging.runtime.lookup(isa, selector).is_some())
    }

    /// `method` を行う。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方と、来ることの無いイベントを待つ `run` は `Unsupported` @test(sake-mac::messaging an_application_waiting_for_events_stops)
    /// - 後: デリゲートが受ける知らせを macOS の順に送らせる @test(sake-mac::messaging an_application_launches_and_terminates_as_on_macos)
    /// - 変える: cpu, messaging, self
    /// - 失敗: 変えうる cpu, messaging, self — 処理の途中で止まる
    pub(super) fn app_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Application) -> Result<(), Stop> {
        let (receiver, value) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let app = messaging.app.as_mut().ok_or_else(|| unhandled(end::Messaging::Receiver))?;
        let expected = if method == Application::Shared { app.meta } else { app.shared };
        // (クラスへ送るメソッドは、`NSApplication` そのものだけが受ける。下のクラスの一つだけのアプリは作り方が違う)
        let received = if method == Application::Shared { self.pointer(receiver)? } else { receiver };
        if received != expected {
            return Err(unhandled(end::Messaging::Receiver));
        }
        match method {
            Application::Shared => cpu.set_reg(Reg::Rax, app.shared),
            Application::SetActivationPolicy => {
                // (測ったのは普通のアプリ (0) だけ)
                if value != 0 {
                    return Err(unhandled(end::Messaging::Argument));
                }
                cpu.set_reg(Reg::Rax, 1);
            }
            Application::SetDelegate => app.delegate = value,
            Application::Run | Application::Terminate => self.next_notice(messaging, cpu, method)?,
        }
        Ok(())
    }

    /// 次に送るメッセージをレジスタに置き、RAX に 1 を返す。送るものが無ければ RAX に 0 を返す。
    fn next_notice(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: Application) -> Result<(), Stop> {
        loop {
            let app = messaging.app.as_mut().ok_or_else(|| unhandled(end::Messaging::Receiver))?;
            let (delegate, note, selectors) = (app.delegate, app.note, app.selectors);
            let notice = if method == Application::Terminate { app.lifecycle.terminate() } else { app.lifecycle.launch() };
            let Some(notice) = notice else {
                // (`run` は起動の後はイベントを待つ。コマンドには送ってくるものが無い)
                if method == Application::Run {
                    return Err(unhandled(end::Messaging::Events));
                }
                cpu.set_reg(Reg::Rax, 0);
                return Ok(());
            };
            // (`applicationShouldTerminate:` の答えに従う動きは測っていない)
            if method == Application::Terminate && self.responds(messaging, delegate, b"applicationShouldTerminate:")? {
                return Err(unhandled(end::Messaging::Framework(end::Name::new(b"applicationShouldTerminate:"))));
            }
            let found = selectors.iter().find(|(known, _, _)| *known == notice);
            let Some((_, name, selector)) = found else { return Err(Stop::End(crate::end::state("知らせのセレクタが表に無い"))) };
            if self.responds(messaging, delegate, name)? {
                cpu.set_reg(Reg::Rdi, delegate);
                cpu.set_reg(Reg::Rsi, *selector);
                cpu.set_reg(Reg::Rdx, note);
                cpu.set_reg(Reg::Rax, 1);
                return Ok(());
            }
        }
    }
}
