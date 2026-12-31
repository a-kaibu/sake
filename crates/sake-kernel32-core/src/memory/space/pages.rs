//! ページの並びの確定と解除。

use kome::{Prot, Resource};
use sake_winapi::step::Halt;

use super::{Vm, broken};
use crate::memory::pages::Pages;
use crate::memory::regions::Region;

/// 権限が同じページの並びと、その権限 (確定していなければ `None`)。
type Run = (Pages, Option<Prot>);

const fn region_of(pages: Pages) -> Region {
    Region { base: pages.first, len: pages.len() }
}

/// 権限ごとの並び。一つの呼び出しの範囲はたいてい少ないので、少ないうちは置き場を確保しない。
pub(crate) type Runs = smallvec::SmallVec<[Run; 4]>;

impl Vm<'_> {
    /// `at` を含むマッピングの権限と、`end` までで切ったその終わり。
    pub(crate) fn mapping_span(&mut self, at: u32, end: u32) -> Result<(Option<Prot>, u32), Halt> {
        let mapping = self.mapper.next(at)?.filter(|mapping| mapping.first <= at).ok_or(broken("領域の中に穴がある"))?;
        Ok((mapping.backed.then_some(mapping.prot), mapping.last.saturating_add(1).min(end)))
    }

    /// `pages` を、権限ごとの並びに分ける。
    pub(crate) fn runs(&mut self, pages: Pages) -> Result<Runs, Halt> {
        let mut runs = Runs::new();
        let mut at = pages.first;
        while at < pages.end {
            let (committed, end) = self.mapping_span(at, pages.end)?;
            runs.push((Pages { first: at, end }, committed));
            at = end;
        }
        Ok(runs)
    }

    /// `pages` を権限 `prot` で確定する。確定済みのページは権限だけ変える。途中で資源が尽きたら、
    /// この呼び出しで確定した所を予約に戻し、変えた権限を元に戻す。
    ///
    /// # Errors
    /// kome の失敗。
    pub fn commit_pages(&mut self, pages: Pages, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        let mut done = Runs::new();
        for (run, committed) in self.runs(pages)? {
            let region = region_of(run);
            let outcome = match committed {
                Some(current) if current == prot => continue,
                Some(_) => self.mapper.protect(region, prot)?,
                None => {
                    self.mapper.unmap(region)?;
                    let outcome = self.mapper.commit(region, prot)?;
                    if outcome.is_err() {
                        self.mapper.reserve(region)?.map_err(Halt::Exhausted)?;
                    }
                    outcome
                }
            };
            if let Err(resource) = outcome {
                self.undo(done)?;
                return Ok(Err(resource));
            }
            done.push((run, committed));
        }
        Ok(Ok(()))
    }

    /// 並びを、変える前の権限 (確定していなかった所は予約) に戻す。
    fn undo(&mut self, done: Runs) -> Result<(), Halt> {
        for (run, before) in done {
            match before {
                Some(prot) => self.mapper.protect(region_of(run), prot)?.map_err(Halt::Exhausted)?,
                None => self.decommit_run(run)?,
            }
        }
        Ok(())
    }

    /// 確定した並びを予約に戻す。
    pub(crate) fn decommit_run(&mut self, run: Pages) -> Result<(), Halt> {
        let region = region_of(run);
        self.mapper.give_back(region)?;
        self.mapper.reserve(region)?.map_err(Halt::Exhausted)
    }
}
