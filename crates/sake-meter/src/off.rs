//! 測らない計測器と、借りた計測器。

use super::*;

/// 何もしない計測器 (計測しない実行)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Off;

impl Meter for Off {
    fn enter(&mut self, _frame: Frame) -> Open {
        Open::at(0)
    }

    fn leave(&mut self, _open: Open) {}

    #[flux_rs::spec(fn(&mut Self, u64))]
    fn steps(&mut self, _steps: u64) {}

    fn sampling(&self) -> Option<NonZeroU64> {
        None
    }

    #[flux_rs::spec(fn(&mut Self, &str, core::ops::Range<u32>))]
    fn module(&mut self, _name: &str, _at: core::ops::Range<u32>) {}

    #[flux_rs::spec(fn(&mut Self, u32, &str))]
    fn symbol(&mut self, _addr: u32, _name: &str) {}

    #[flux_rs::spec(fn(&mut Self, u64, Event))]
    fn event(&mut self, _at_ns: u64, _event: Event) {}

    fn block(&mut self, _run: BlockRun) {}

    fn wants_args(&mut self, _module: &str, _name: &str) -> bool {
        false
    }

    fn missing(&mut self, _module: &str, _symbol: &str, _called: bool) {}

    #[flux_rs::spec(fn(&mut Self, &str, u64))]
    fn stat(&mut self, _key: &'static str, _value: u64) {}
}

/// 借りた計測器も計測器である。
impl<M: Meter + ?Sized> Meter for &mut M {
    fn enter(&mut self, frame: Frame) -> Open {
        (**self).enter(frame)
    }

    fn leave(&mut self, open: Open) {
        (**self).leave(open);
    }

    #[flux_rs::spec(fn(&mut Self, u64))]
    fn steps(&mut self, steps: u64) {
        (**self).steps(steps);
    }

    fn sampling(&self) -> Option<NonZeroU64> {
        (**self).sampling()
    }

    #[flux_rs::spec(fn(&mut Self, &str, core::ops::Range<u32>))]
    fn module(&mut self, name: &str, at: core::ops::Range<u32>) {
        (**self).module(name, at);
    }

    #[flux_rs::spec(fn(&mut Self, u32, &str))]
    fn symbol(&mut self, addr: u32, name: &str) {
        (**self).symbol(addr, name);
    }

    #[flux_rs::spec(fn(&mut Self, u64, Event))]
    fn event(&mut self, at_ns: u64, event: Event) {
        (**self).event(at_ns, event);
    }

    fn block(&mut self, run: BlockRun) {
        (**self).block(run);
    }

    fn wants_args(&mut self, module: &str, name: &str) -> bool {
        (**self).wants_args(module, name)
    }

    fn missing(&mut self, module: &str, symbol: &str, called: bool) {
        (**self).missing(module, symbol, called);
    }

    #[flux_rs::spec(fn(&mut Self, &str, u64))]
    fn stat(&mut self, key: &'static str, value: u64) {
        (**self).stat(key, value);
    }
}
