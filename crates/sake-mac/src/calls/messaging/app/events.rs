//! `run` を呼ばず自分でイベントを取り出すアプリの呼び出し: 取り出し、`sendEvent:`、`NSEvent`、`NSDate`。
//!
//! 操作は、左の押し下げと離しの二つのイベントになる。動作は、離しを `sendEvent:` に渡したときに送る (macOS の記録
//! `guest/mac/golden/appkit-loop.stdout`)。待ち方の決まりは sake-mac-core の `appkit::events`。

use kome::Instant;
use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::appkit::events::{self, Empty, Idle, Phase, Polling};
use sake_mac_core::appkit::library::{Class, DateMethod, EventMethod};
use sake_ordered::BTreeMap;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{Queued, app, argument, receiver, send, yes};
use crate::calls::{Messaging, Service, Stop, xmm};
use crate::end;

/// 取り出しの呼び出しの頼み。
#[derive(Clone, Copy, Debug)]
struct Request {
    mask: u64,
    until: u64,
    take: bool,
}

/// 返したイベント。
#[derive(Clone, Copy, Debug)]
struct Happening {
    phase: Phase,
    /// 離しが運ぶ操作。
    queued: Option<Queued>,
}

/// 自分でイベントを取り出すアプリの状態。
#[derive(Clone, Debug, Default)]
pub(super) struct Pumping {
    /// 続いている取り出し (知らせの中でさらに取り出せば、後ろに積む)。
    requests: Vec<Request>,
    /// 押し下げを返して、離しをまだ返していない操作。
    releasing: Option<Queued>,
    /// 返したイベントのオブジェクト。
    happenings: BTreeMap<u64, Happening>,
    /// `NSDate` のオブジェクトから、時刻。
    dates: BTreeMap<u64, u64>,
    /// `distantPast` と `distantFuture` のオブジェクト (何度聞いても同じもの)。
    distant: [Option<u64>; 2],
    polling: Polling,
}

impl Pumping {
    /// 待っている取り出しが、次に起きる時刻。期限の無い待ちは `None`。
    pub(super) fn deadline(&self) -> Option<u64> {
        let request = self.requests.last()?;
        let until = self.polling.resting().or(Some(request.until))?;
        (until != u64::MAX).then_some(until)
    }

    /// 解放するオブジェクト `at` の状態を捨てる。
    pub(super) fn forget(&mut self, at: u64) {
        self.happenings.remove(&at);
        self.dates.remove(&at);
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// イベントの取り出しを、次に送るものか答えが決まるまで進める。答えは RDX (無ければ 0) で、RAX は 0。
    pub(super) fn await_event(&mut self, messaging: &mut Messaging, cpu: &mut Cpu) -> Result<(), Stop> {
        if self.returned(messaging, cpu, false)? {
            return Ok(());
        }
        loop {
            let request = app(messaging)?.pumping.requests.last().copied().ok_or_else(receiver)?;
            if self.launched(messaging, cpu)? || self.ring(messaging, cpu, false)? {
                app(messaging)?.pumping.polling.delivered();
                return Ok(());
            }
            if let Some(event) = self.happen(messaging, request)? {
                return Self::answer_event(messaging, cpu, event);
            }
            self.validate_menus(messaging)?;
            let now = self.host.now().nanos();
            let state = app(messaging)?;
            let interactive = state.interactive;
            let timer = state.timers.deadline();
            match state.pumping.polling.nothing(Empty { now, until: request.until, interactive }) {
                Idle::Nil => return Self::answer_event(messaging, cpu, 0),
                Idle::Wait(_) if interactive => return Err(Stop::Wait),
                Idle::Wait(until) => {
                    let wake = timer.into_iter().fold(until, u64::min);
                    // (期限もタイマーも操作する呼ぶ側も無ければ、起こすものは無い)
                    if wake == u64::MAX {
                        return Err(super::unhandled(end::Messaging::Events));
                    }
                    self.host.sleep_until(Instant::from_nanos(wake));
                }
            }
        }
    }

    /// 取り出しを終えて、`event` (無ければ 0) を返す。
    fn answer_event(messaging: &mut Messaging, cpu: &mut Cpu, event: u64) -> Result<(), Stop> {
        app(messaging)?.pumping.requests.pop();
        send(cpu, None);
        cpu.set_reg(Reg::Rdx, event);
        Ok(())
    }

    /// `finishLaunching` の後の初めの取り出しは、デリゲートに `applicationDidFinishLaunching:` を送る。
    fn launched(&mut self, messaging: &mut Messaging, cpu: &mut Cpu) -> Result<bool, Stop> {
        let state = app(messaging)?;
        let Some(notice) = state.lifecycle.launched() else { return Ok(false) };
        let delegate = state.delegate;
        let found = state.page.selectors.iter().find(|(known, _, _)| *known == notice).copied();
        let Some((_, name, selector)) = found else { return Ok(false) };
        if !self.responds(messaging, delegate, name)? {
            return Ok(false);
        }
        let note = self.lifecycle_note(messaging, notice)?;
        send(cpu, Some(app(messaging)?.message(delegate, selector, note)));
        Ok(true)
    }

    /// `request` が受けるイベントがあれば、そのオブジェクトを作る。
    fn happen(&mut self, messaging: &mut Messaging, request: Request) -> Result<Option<u64>, Stop> {
        let state = app(messaging)?;
        let (phase, queued) = match (state.pumping.releasing, state.pressed.front()) {
            (Some(releasing), _) => (Phase::Up, Some(releasing)),
            (None, Some(_)) => (Phase::Down, None),
            (None, None) => return Ok(None),
        };
        if !phase.within(request.mask) {
            return Ok(None);
        }
        let at = self.instance(messaging, Class::Event)?;
        let state = app(messaging)?;
        // (覗くだけの取り出しは、操作を残し、そのイベントを `sendEvent:` に渡しても何も送らない)
        let queued = if request.take {
            match phase {
                Phase::Down => state.pumping.releasing = state.pressed.pop_front(),
                Phase::Up => state.pumping.releasing = None,
            }
            queued
        } else {
            None
        };
        state.pumping.happenings.insert(at, Happening { phase, queued });
        state.pumping.polling.delivered();
        Ok(Some(at))
    }

    /// `-[NSApplication sendEvent:]`: 離しが運ぶ操作の動作を送る。
    pub(super) fn send_event(&mut self, messaging: &mut Messaging, cpu: &mut Cpu) -> Result<(), Stop> {
        let (this, event) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx));
        let state = app(messaging)?;
        if this != state.page.shared {
            return Err(receiver());
        }
        let queued = match event {
            0 => None,
            event => state.pumping.happenings.get(&event).ok_or_else(argument)?.queued,
        };
        let message = match queued {
            Some(queued) => {
                state.lifecycle.dispatch();
                self.receiving(messaging, queued)?
            }
            None => None,
        };
        send(cpu, message);
        Ok(())
    }

    /// `NSEvent` のメソッドと、取り出しの始め。
    pub(super) fn event_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: EventMethod) -> Result<(), Stop> {
        let this = cpu.reg(Reg::Rdi);
        let answer = match method {
            EventMethod::Next => {
                let (mask, date, mode, take) = (cpu.reg(Reg::Rdx), cpu.reg(Reg::R10), cpu.reg(Reg::R8), yes(cpu.reg(Reg::R9)));
                let state = app(messaging)?;
                // (測ったモードは、既定と共通の二つ)
                if this != state.page.shared || !state.page.modes.contains(&mode) {
                    return Err(receiver());
                }
                let until = *state.pumping.dates.get(&date).ok_or_else(argument)?;
                state.pumping.requests.push(Request { mask, until, take });
                0
            }
            EventMethod::UpdateWindows => {
                if this != app(messaging)?.page.shared {
                    return Err(receiver());
                }
                self.validate_menus(messaging)?;
                0
            }
            EventMethod::Type => app(messaging)?.pumping.happenings.get(&this).ok_or_else(receiver)?.phase.number(),
            // (操作は、修飾キーを押さずに行う)
            EventMethod::ModifierFlags => app(messaging)?.pumping.happenings.get(&this).map(|_| 0).ok_or_else(receiver)?,
            // (部品の枠を持たないので、押した点は分からない)
            EventMethod::Location => return Err(argument()),
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `NSDate` のクラスメソッド。
    pub(super) fn date_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: DateMethod) -> Result<(), Stop> {
        if cpu.reg(Reg::Rdi) != app(messaging)?.class(Class::Date)? {
            return Err(receiver());
        }
        let answer = match method {
            DateMethod::Past => self.distant(messaging, 0, 0)?,
            DateMethod::Future => self.distant(messaging, 1, u64::MAX)?,
            DateMethod::SinceNow => {
                let now = self.host.now().nanos();
                let until = events::since(now, xmm::double(cpu, 0).ok_or_else(argument)?).ok_or_else(argument)?;
                self.date(messaging, until)?
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }

    /// `until` を指す新しい `NSDate`。
    fn date(&mut self, messaging: &mut Messaging, until: u64) -> Result<u64, Stop> {
        let at = self.instance(messaging, Class::Date)?;
        app(messaging)?.pumping.dates.insert(at, until);
        Ok(at)
    }

    /// 一つだけの `distantPast` (`which` が 0) か `distantFuture` (1)。
    fn distant(&mut self, messaging: &mut Messaging, which: usize, until: u64) -> Result<u64, Stop> {
        if let Some(at) = app(messaging)?.pumping.distant.get(which).copied().flatten() {
            return Ok(at);
        }
        let at = self.date(messaging, until)?;
        messaging.objects.retain(at);
        if let Some(kept) = app(messaging)?.pumping.distant.get_mut(which) {
            *kept = Some(at);
        }
        Ok(at)
    }
}
