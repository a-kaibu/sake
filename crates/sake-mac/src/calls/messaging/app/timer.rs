//! `NSTimer` と `NSRunLoop` の呼び出し。時刻と順番の決まりは sake-mac-core の `appkit::timers`。

use sake_mac_core::appkit::library::{Class, TimerMethod};
use sake_mac_core::appkit::timers::{self, Making, Rung};
use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::{app, argument, receiver, send, yes};
use crate::calls::{Messaging, Service, Stop, xmm};

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 次に送るメッセージをレジスタに置く。
    /// 鳴る時の来たタイマーがあれば、その動作を送る。
    pub(super) fn ring(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, modal: bool) -> Result<bool, Stop> {
        let now = self.host.now().nanos();
        let state = app(messaging)?;
        let due = if modal { state.timers.due_modal(now) } else { state.timers.due(now) };
        let Some(at) = due else { return Ok(false) };
        let Some(timer) = state.timers.get(at) else { return Ok(false) };
        let plan = timer.plan;
        state.firing = Some(at);
        send(cpu, Some(state.message(plan.target, plan.selector, at)));
        Ok(true)
    }

    /// タイマー `at` の動作が戻った。
    pub(super) fn rang(&mut self, messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        let now = self.host.now().nanos();
        if app(messaging)?.timers.fired(Rung { at, now }) {
            Self::let_go(messaging, at)?;
        }
        Ok(())
    }

    /// 実行ループが止めたタイマー `at` と、その相手と `userInfo` を手放す。
    pub(super) fn let_go(messaging: &mut Messaging, at: u64) -> Result<(), Stop> {
        let plan = app(messaging)?.timers.get(at).ok_or_else(receiver)?.plan;
        for held in [at, plan.target, plan.info] {
            messaging.objects.autorelease(held);
        }
        Ok(())
    }

    /// タイマー `at` を実行ループに足す。`common` は共通のモード。
    pub(super) fn schedule(messaging: &mut Messaging, at: u64, common: bool) -> Result<(), Stop> {
        let timers = &mut app(messaging)?.timers;
        let added = if common { timers.add_common(at) } else { timers.add(at) };
        if added.ok_or_else(argument)? {
            let plan = app(messaging)?.timers.get(at).ok_or_else(argument)?.plan;
            for held in [at, plan.target, plan.info] {
                messaging.objects.retain(held);
            }
        }
        Ok(())
    }

    /// `NSTimer` と `NSRunLoop` のメソッド。
    pub(super) fn timer_call(&mut self, messaging: &mut Messaging, cpu: &mut Cpu, method: TimerMethod) -> Result<(), Stop> {
        let (this, value, fourth) = (cpu.reg(Reg::Rdi), cpu.reg(Reg::Rdx), cpu.reg(Reg::R10));
        let answer = match method {
            TimerMethod::Make | TimerMethod::Schedule => {
                if this != app(messaging)?.class(Class::Timer)? {
                    return Err(receiver());
                }
                let (info, repeats) = (cpu.reg(Reg::R8), yes(cpu.reg(Reg::R9)));
                let interval = timers::interval(xmm::double(cpu, 0).ok_or_else(argument)?).ok_or_else(argument)?;
                let now = self.host.now().nanos();
                let at = self.instance(messaging, Class::Timer)?;
                app(messaging)?.timers.make(Making { at, interval, info, target: value, selector: fourth, repeats, now });
                if method == TimerMethod::Schedule {
                    Self::schedule(messaging, at, false)?;
                }
                at
            }
            TimerMethod::MainLoop => {
                if this != app(messaging)?.class(Class::RunLoop)? {
                    return Err(receiver());
                }
                app(messaging)?.page.run_loop
            }
            TimerMethod::Add => {
                let state = app(messaging)?;
                // (測ったモードは、既定と共通の二つ)
                if this != state.page.run_loop || !state.page.modes.contains(&fourth) {
                    return Err(receiver());
                }
                let [_, common] = state.page.modes;
                Self::schedule(messaging, value, fourth == common)?;
                0
            }
            TimerMethod::IsValid => u64::from(app(messaging)?.timers.get(this).ok_or_else(receiver)?.valid()),
            TimerMethod::Interval => {
                let seconds = app(messaging)?.timers.get(this).ok_or_else(receiver)?.seconds();
                return xmm::set_double(cpu, seconds.to_bits()).ok_or_else(argument);
            }
            // (止めたタイマーの `userInfo` は測っていない)
            TimerMethod::UserInfo => app(messaging)?.timers.get(this).filter(|timer| timer.valid()).ok_or_else(receiver)?.plan.info,
            TimerMethod::Invalidate => {
                if app(messaging)?.timers.invalidate(this).ok_or_else(receiver)? {
                    Self::let_go(messaging, this)?;
                }
                0
            }
        };
        cpu.set_reg(Reg::Rax, answer);
        Ok(())
    }
}
