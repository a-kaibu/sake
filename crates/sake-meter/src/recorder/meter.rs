//! 記録する計測器としての受け口。

use super::*;

impl<C: Clock, A: Allocs> Meter for Recorder<C, A> {
    fn enter(&mut self, frame: Frame) -> Open {
        let parent = self.current();
        let node = self.child(parent, frame);
        if let Some(entry) = self.nodes.get_mut(node.0) {
            entry.calls = entry.calls.saturating_add(1);
        }
        let start = self.allocs.totals();
        let start_ns = self.now();
        self.stack.push(Opened { node, start_ns, start });
        Open::at(self.stack.len())
    }

    fn leave(&mut self, open: Open) {
        let depth = open.depth();
        if depth == 0 || depth > self.stack.len() {
            self.unbalanced = self.unbalanced.saturating_add(1);
            return;
        }
        while self.stack.len() > depth {
            self.close();
            self.unbalanced = self.unbalanced.saturating_add(1);
        }
        self.close();
    }

    #[flux_rs::spec(fn(&mut Self, u64))]
    fn steps(&mut self, steps: u64) {
        let at = self.current();
        if let Some(node) = self.nodes.get_mut(at.0) {
            node.steps = node.steps.saturating_add(steps);
        }
    }

    fn sampling(&self) -> Option<NonZeroU64> {
        self.sampling
    }

    #[flux_rs::spec(fn(&mut Self, &str, core::ops::Range<u32>))]
    fn module(&mut self, name: &str, at: core::ops::Range<u32>) {
        self.names.module(name, at);
    }

    #[flux_rs::spec(fn(&mut Self, u32, &str))]
    fn symbol(&mut self, addr: u32, name: &str) {
        self.names.symbol(addr, name);
    }

    #[flux_rs::spec(fn(&mut Self, u64, Event))]
    fn event(&mut self, at_ns: u64, event: Event) {
        if self.events.len() >= self.max_events {
            self.dropped = self.dropped.saturating_add(1);
            return;
        }
        let wall_ns = self.now().saturating_sub(self.start_ns);
        self.events.push((wall_ns, at_ns, event));
    }

    fn block(&mut self, run: BlockRun) {
        let stat = self.blocks.of(run.tier).entry(run.entry).or_default();
        stat.calls = stat.calls.saturating_add(1);
        stat.steps = stat.steps.saturating_add(run.steps);
        if let Some(count) = stat.exits.get_mut(run.exit.index()) {
            *count = count.saturating_add(1);
        }
    }

    fn wants_args(&mut self, module: &str, name: &str) -> bool {
        self.capture.take(module, name)
    }

    fn missing(&mut self, module: &str, symbol: &str, called: bool) {
        let seen = self.missing.entry((module.to_owned(), symbol.to_owned())).or_insert(false);
        *seen = *seen || called;
    }

    #[flux_rs::spec(fn(&mut Self, &str, u64))]
    fn stat(&mut self, key: &'static str, value: u64) {
        self.stats.insert(key, value);
    }
}
