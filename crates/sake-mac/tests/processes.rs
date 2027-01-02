//! `guest/mac/processes.m` を自前の libSystem で動かし、プロセスの組と `getrusage` を macOS の記録と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;
#[cfg(test)]
#[path = "common/record.rs"]
mod record;

#[cfg(test)]
mod processes {
    use crate::record;

    /// `getpgid`・`getsid`・`getrusage` の答え。
    #[test]
    fn the_answers_are_the_ones_macos_gives() {
        record::matches_record("processes", "processes");
    }
}
