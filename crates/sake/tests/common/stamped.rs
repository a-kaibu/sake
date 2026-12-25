//! ファイルの時刻と番号の模型 (`svc::stamps::Stamps` と比べる)。

use std::collections::BTreeMap;

use sake::svc::stamps::Wish;

/// 作った時刻、触れた時刻、書いた時刻、番号。
pub type Times = (u64, u64, u64, u64);

/// 時刻と番号の模型: 道筋ごとの (作った時刻、触れた時刻、書いた時刻、番号) と、最後に渡した番号と、空いた名前の (前のファイルの作った時刻、
/// 空いた時刻) の全て。
#[derive(Default)]
pub struct Stamped {
    pub known: BTreeMap<Vec<&'static str>, Times>,
    last: u64,
    left: BTreeMap<Vec<&'static str>, (u64, u64)>,
}

impl Stamped {
    fn fresh(&mut self, at: &[&'static str], created: u64, now: u64) -> Times {
        self.last = self.last.saturating_add(1);
        self.known.insert(at.to_vec(), (created, now, now, self.last));
        (created, now, now, self.last)
    }

    pub fn of(&mut self, at: &[&'static str], now: u64) -> Times {
        self.known.get(at).copied().unwrap_or_else(|| self.fresh(at, now, now))
    }

    pub fn wrote(&mut self, at: &[&'static str], now: u64, [accessed_stays, written_stays]: [bool; 2]) {
        let (created, accessed, written, number) = self.of(at, now);
        self.known.insert(at.to_vec(), (created, if accessed_stays { accessed } else { now }, if written_stays { written } else { now }, number));
    }

    pub fn wish(&mut self, at: &[&'static str], now: u64, [created, accessed, written]: [Wish; 3]) {
        let old = self.of(at, now);
        let decided = |wish, time| if let Wish::Set(wanted) = wish { wanted } else { time };
        self.known.insert(at.to_vec(), (decided(created, old.0), decided(accessed, old.1), decided(written, old.2), old.3));
    }

    fn above(&mut self, at: &[&'static str], now: u64) {
        if let Some((_, above)) = at.split_last() {
            self.wrote(above, now, [false; 2]);
        }
    }

    /// 空いてから 15 秒までの名前の、前のファイルの作った時刻。
    fn heir(&self, at: &[&'static str], now: u64) -> Option<u64> {
        self.left.get(at).filter(|(_, gone)| now.saturating_sub(*gone) <= 150_000_000).map(|(created, _)| *created)
    }

    pub fn born(&mut self, at: &[&'static str], file: bool, now: u64) -> Times {
        self.above(at, now);
        let created = self.heir(at, now).filter(|_| file).unwrap_or(now);
        self.fresh(at, created, now)
    }

    pub fn removed(&mut self, at: &[&'static str], file: bool, now: u64) {
        let (created, ..) = self.of(at, now);
        self.known.remove(at);
        if file {
            self.left.insert(at.to_vec(), (created, now));
        }
        self.above(at, now);
    }

    pub fn moved(&mut self, from: &[&'static str], to: &[&'static str], over: bool, now: u64) {
        let (created, accessed, written, number) = self.of(from, now);
        if over {
            self.removed(to, true, now);
        }
        self.known.remove(to);
        self.left.insert(from.to_vec(), (created, now));
        self.known = core::mem::take(&mut self.known).into_iter().map(|(at, stamp)| match at.strip_prefix(from) {
            Some(rest) => (to.iter().chain(rest).copied().collect(), stamp),
            None => (at, stamp),
        }).collect();
        if let Some(created) = self.heir(to, now) {
            self.known.insert(to.to_vec(), (created, accessed, written, number));
        }
        self.above(from, now);
        self.above(to, now);
    }
}
