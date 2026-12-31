//! `-[NSApplication run]`: 操作で溜まった動作と時が来たタイマーを、一つずつ送る。

use sake_core::host::{Clock, Console};
use sake_mac_core::appkit::Notice;
use sake_x64::{Cpu, Reg};
use super::super::{Messaging, unhandled};
use crate::calls::{Service, Stop};
use kome::Instant;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_process::input::Input;
use crate::end;
use super::{yes, Answering, Queued, SELECTOR_MOST, receiver, Message, send, Next, app};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `queued` を送るメッセージ。相手の無い動作を受けるものが無ければ `None` (何も起きない)。
    ///
    /// 応答の連なりは、窓の入力先から窓まで、`NSApp`、そのデリゲートの順 (macOS の記録 `guest/mac/golden/appkit-chain.stdout`)。
    pub(super) fn receiving(&mut self, messaging: &mut Messaging, queued: Queued) -> Result<Option<Message>, Stop> {
        match queued {
            Queued::Message(message) => Ok(Some(message)),
            Queued::Chain { selector, sender } => self.chained(messaging, selector, sender, sender),
            Queued::Answer { window, code } => self.answer_sheet(messaging, window, code),
            Queued::Picked(color) => self.picked(messaging, color),
            Queued::Chose(face) => self.chose(messaging, face),
        }
    }

    /// 相手の無い `selector` を、`from` の窓の応答の連なりの受けるものに、`argument` を渡して送る。
    pub(super) fn chained(&mut self, messaging: &mut Messaging, selector: u64, from: u64, argument: u64) -> Result<Option<Message>, Stop> {
        let name = self.string(selector, SELECTOR_MOST)?;
        let state = app(messaging)?;
        let mut chain = state.screen.chain(from);
        chain.extend([state.page.shared, state.delegate]);
        for receiver in chain {
            if self.responds(messaging, receiver, &name)? {
                return Ok(Some(app(messaging)?.message(receiver, selector, argument)));
            }
        }
        Ok(None)
    }

    /// 直前に送ったもの (タイマーの動作、シートの答えのブロック) が戻った後始末。ブロックを片付ける呼び出しを送るなら真。
    ///
    /// 鳴ったタイマーと答え終えたシートの後始末は、次の知らせを決める前: ブロックの片付けを呼んで戻っても知らせを失わない。
    /// `ending` (終えるとき) は、ブロックを片付けずにプロセスが終わる。
    pub(super) fn returned(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, ending: bool) -> Result<bool, Stop> {
        if let Some(fired) = app(messaging)?.firing.take() {
            self.rang(messaging, fired)?;
        }
        app(messaging)?.painting.settle();
        if let Some(block) = app(messaging)?.dropping.take() {
            self.libc.heap.release(block);
        }
        if let Some(Answering { window, block }) = app(messaging)?.answering.take() {
            Self::end_sheet(messaging, window)?;
            if !ending && let Some(message) = self.drop_block(messaging, block)? {
                send(cpu, Some(message));
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn next_message(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, next: Next) -> Result<(), Stop> {
        if cpu.reg(Reg::Rdi) != app(messaging)?.page.shared {
            return Err(receiver());
        }
        // (直前に送ったものの答え)
        let mut told = yes(cpu.reg(Reg::Rdx));
        if self.returned(messaging, cpu, next == Next::Terminate)? {
            return Ok(());
        }
        loop {
            let state = app(messaging)?;
            let (delegate, shared) = (state.delegate, state.page.shared);
            let selectors = state.page.selectors;
            let notice = match next {
                Next::Terminate => state.lifecycle.terminate(),
                Next::Run => state.lifecycle.run(told),
                Next::Launch => state.lifecycle.launch(),
            };
            told = false;
            let Some(notice) = notice else {
                if next != Next::Run {
                    send(cpu, None);
                    return Ok(());
                }
                // (`run` は起動の後は操作を待つ。操作する呼ぶ側がいなければ、送ってくるものは無い)
                loop {
                    loop {
                        // (`stop:` の後は、操作を一つ送り終えたら `run` が戻る)
                        if app(messaging)?.lifecycle.returns() {
                            send(cpu, None);
                            return Ok(());
                        }
                        let Some(queued) = app(messaging)?.pressed.pop_front() else { break };
                        app(messaging)?.lifecycle.dispatch();
                        if let Some(message) = self.receiving(messaging, queued)? {
                            send(cpu, Some(message));
                            return Ok(());
                        }
                    }
                    if self.ring(messaging, cpu, false)? {
                        return Ok(());
                    }
                    self.validate_menus(messaging)?;
                    let state = app(messaging)?;
                    if state.interactive {
                        return Err(Stop::Wait);
                    }
                    // (操作する呼ぶ側がいなければ、次に起きるのはタイマーだけ)
                    let until = state.timers.deadline().ok_or_else(|| unhandled(end::Messaging::Events))?;
                    self.host.sleep_until(Instant::from_nanos(until));
                };
            };
            // (`applicationShouldTerminate:` の答えに従う動きは測っていない)
            if next == Next::Terminate && self.responds(messaging, delegate, b"applicationShouldTerminate:")? {
                return Err(unhandled(end::Messaging::Framework(end::Name::new(b"applicationShouldTerminate:"))));
            }
            let found = selectors.iter().find(|(known, _, _)| *known == notice);
            let Some((_, name, selector)) = found else { return Err(Stop::End(crate::end::state("知らせのセレクタが表に無い"))) };
            let selector = *selector;
            if notice == Notice::Terminate || self.responds(messaging, delegate, name)? {
                let (target, argument) = match notice {
                    Notice::Terminate => (shared, 0),
                    Notice::AskAfterLastWindow => (delegate, shared),
                    Notice::WillFinishLaunching | Notice::DidFinishLaunching | Notice::WillTerminate => (delegate, self.lifecycle_note(messaging, notice)?),
                };
                send(cpu, Some(app(messaging)?.message(target, selector, argument)));
                return Ok(());
            }
        }
    }
}
