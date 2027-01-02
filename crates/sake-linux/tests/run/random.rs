//! 呼ぶたびに違う乱数を返す入力での、`/proc/sys/kernel/random`。

use super::*;

/// 何も届かず、乱数を呼ばれるたびに変える入力。
struct Counting(u8);

impl Input for Counting {
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        Ok(&[])
    }

    fn wait(&mut self, _limit: Option<Span>) -> Result<Arrival, StorageError> {
        Ok(Arrival::Ended)
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        Ok(true)
    }

    fn consume(&mut self, _count: usize) {}

    fn random(&mut self, out: &mut [u8]) -> Result<(), StorageError> {
        self.0 = self.0.wrapping_add(1);
        out.fill(self.0);
        Ok(())
    }
}

#[test]
fn only_the_boot_identifier_keeps_its_random_bytes() {
    let (outcome, out) = start_with(FakeHost::new(Behavior::default()), linux::PROCESS, &[c"guest", c"random_settings"], &mut Counting(0), Options::default());
    let out = String::from_utf8_lossy(&out).into_owned();
    assert_eq!(outcome.end, End::Exited(0), "{out}");
    for line in ["boot stays 1\n", "child boot stays 1\n", "fresh changes 1\n"] {
        assert!(out.contains(line), "{line}{out}");
    }
}
