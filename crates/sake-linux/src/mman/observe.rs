//! メモリの使い方を調べ、内容を読み書きする。

use sake_linux_core::signals::frame_a64::Level;
use sake_linux_core::memory_lock::Allowance;
use sake_linux_core::stat::Memory as Measures;
use sake_linux_core::stat::Span;
use sake_linux_core::status::{Mapped, Sizes, tables};
use kome::{Access, Prot};
use sake_mem::guest::len64;
use sake_guestmem::region::Region;
use sake_process::areas::{Kind, SharedObject};
use sake_process::demand::Demand;
use sake_process::space::{PAGE_BYTES, page_down, page_up};
use crate::end::{End, state};
use super::{PROT_READ, PROT_EXEC, ProcessMemory, Strings, protection, Growing};

impl<R: Region> ProcessMemory<'_, R> {
    /// 分け合う所の全てに内容を置く。写す前に呼べば、写した後に初めて触れるページも同じ内容になる。
    ///
    /// # 契約
    /// - 拒む: 資源の上限と kome の失敗なら `End`
    /// - 後: 分け合う所の全てに内容がある @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.space — 前の部分を置いた後で止まる
    pub(crate) fn fill_shared(&mut self) -> Result<(), End> {
        for area in self.layout.areas.as_slice().iter().filter(|area| matches!(area.kind, Kind::Shared(SharedObject::Anonymous { .. }))) {
            self.space.fill(&(area.start..area.end), area.prot)?;
        }
        Ok(())
    }

    /// 約束した量のうち、写したプロセスと分け合わない所 (書ける対応づけ) の大きさ。
    pub(crate) fn committed(&self) -> u64 {
        let mut committed = 0_u64;
        for area in self.layout.areas.as_slice() {
            if !matches!(area.kind, Kind::Shared(_)) && area.prot.allows(Access::Write) {
                committed = committed.saturating_add(area.end.saturating_sub(area.start));
            }
        }
        committed
    }

    /// 共有の無名の対応づけごとの、番号と大きさと置いてある量。写したプロセスは同じ番号を持つ。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 共有の所それぞれの置いてある量 @test(processes_behave_like_linux)
    pub(crate) fn shared_resident(&self) -> Result<Vec<(SharedObject, u64, u64)>, End> {
        let mut found = Vec::new();
        for area in self.layout.areas.as_slice() {
            // (System V の共有メモリは、組ごとに別に数える)
            if let Kind::Shared(number @ SharedObject::Anonymous { .. }) = area.kind {
                found.push((number, area.end.saturating_sub(area.start), self.space.resident_between(&(area.start..area.end))?));
            }
        }
        Ok(found)
    }

    /// 引数の権限の旗を、このプロセスの権限にする。
    pub(super) const fn asked(&self, bits: u32) -> Prot {
        if self.layout.read_executes && bits & PROT_READ != 0 { protection(bits | PROT_EXEC) } else { protection(bits) }
    }

    /// このメモリを使うプロセスの、固定してよい量を `allowance` にする。
    pub(crate) const fn allow_locks(&mut self, allowance: Allowance) {
        self.layout.allowance = allowance;
    }

    /// 触れるまで内容を置かないメモリとして見る。スタックは伸びる。
    #[flux_rs::spec(fn(&mut Self) -> Demand<R, Growing>)]
    pub(super) const fn demand(&mut self) -> Demand<'_, R, Growing<'_>> {
        Demand { space: self.space.again(), areas: &mut self.layout.areas, grow: Growing { raised: self.layout.raised, limit: self.layout.stack_limit, allowance: self.layout.allowance, memory: self.layout.memory_limit, entry: match self.layout.abi.kernel_pages() { Some(pages) => pages.entry, None => &[] }, views: &mut self.layout.views } }
    }

    /// 内容を置いていない番地 `at` への `access` を、できるなら許されるようにする: スタックの下ならそこまで伸ばし、使われていて
    /// 権限もあれば、周りに 0 のページを置く。やり直せるかを返す。
    ///
    /// # 契約
    /// - 前: `at` への `access` は今失敗した @caller
    /// - 拒む: kome の失敗と資源の上限なら `End`
    /// - 後: 使われていて権限もある番地なら、そのページに内容を置いて真。Linux がシグナルにする番地なら偽 @test(memory_calls_match_linux) @test(faults_end_with_the_same_signal_as_linux)
    /// - 失敗: 変えうる self — 伸ばした後で資源が尽きる
    #[flux_rs::spec(fn(&mut Self, u64, Access) -> Result<bool, End>)]
    pub(crate) fn touch(&mut self, at: u64, access: Access) -> Result<bool, End> {
        Ok(self.demand().touch(at, access)?)
    }

    /// 番地 `at` が、使っている区画の中か、内容を置いたページにあるか。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: (区画の中か, 内容を置いてある) @test(handlers_run_like_linux)
    pub(crate) fn presence(&mut self, at: u64) -> Result<(bool, bool), End> {
        let mapped = self.layout.areas.at_or_above(at).is_some_and(|area| area.start <= at);
        let present = mapped && self.space.read(at, &mut [0])?;
        Ok((mapped, present))
    }

    /// 内容の無い番地 `at` の変換が、ページ表のどの段で止まるか。4 KiB のページの表は、下の段から 2 MiB・1 GiB・512 GiB の
    /// 範囲を一つの表が受け持ち、範囲に内容のあるページが無ければその表も無い。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 内容のあるページを含む、最も狭い範囲の段 @test(handlers_run_like_linux)
    pub(crate) fn table_level(&self, at: u64) -> Result<Level, End> {
        for (span, level) in [(1_u64 << 21, Level::Three), (1 << 30, Level::Two), (1 << 39, Level::One)] {
            let start = super::place::align_down(at, span);
            if self.space.resident_between(&(start..start.saturating_add(span)))? > 0 {
                return Ok(level);
            }
        }
        Ok(Level::Zero)
    }

    /// 内容を置いてあるバイト数。
    pub(crate) fn resident(&self) -> Result<u64, End> {
        Ok(self.space.resident()?)
    }

    /// 対応づけた量。
    pub(super) fn mapped_bytes(&self) -> u64 {
        let mut size = 0u64;
        for area in self.layout.areas.as_slice() {
            size = size.saturating_add(area.end.saturating_sub(area.start));
        }
        size
    }

    /// `/proc/<番号>/status` に出るメモリの量と、命令の区画をページの境まで広げた長さ。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 対応づけた量を権限で分けた量と、置いた量と、これまでの最大と、置いた所を引くページ表の量 @test(processes_behave_like_linux)
    pub(crate) fn sizes(&self) -> Result<(Sizes, u64), End> {
        let mut sizes = Sizes { largest: self.layout.largest, most: self.layout.most, ..Sizes::default() };
        let mut ranges = Vec::new();
        for area in self.layout.areas.as_slice() {
            let shared = matches!(area.kind, Kind::Shared(_));
            sizes.add(Mapped {
                length: area.end.saturating_sub(area.start),
                writable: area.prot.allows(Access::Write),
                executable: area.prot.allows(Access::Execute),
                stack: area.kind == Kind::Stack,
                shared,
            });
            for placed in self.space.placed_between(&(area.start..area.end))? {
                let held = placed.end.saturating_sub(placed.start);
                if shared {
                    sizes.shared = sizes.shared.saturating_add(held);
                } else {
                    sizes.own = sizes.own.saturating_add(held);
                }
                ranges.push(placed);
            }
        }
        sizes.tables = tables(&ranges);
        sizes.locked = self.locked_bytes();
        let code = self.layout.code;
        let text = page_up(code.end).saturating_sub(page_down(code.start));
        Ok((sizes, text))
    }

    /// `/proc/<番号>/stat` に出るメモリの様子。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 対応づけた量と置いたページの数と、始めに置いた所 @test(processes_behave_like_linux)
    pub(crate) fn measures(&self) -> Result<Measures, End> {
        let resident = self.resident()? / PAGE_BYTES;
        let Strings { at, arguments, environment } = self.layout.strings;
        let (code, data, stack, heap) = (self.layout.code, self.layout.data, self.layout.stack, self.layout.break_start);
        let mut size = 0u64;
        for area in self.layout.areas.as_slice() {
            size = size.saturating_add(area.end.saturating_sub(area.start));
        }
        let middle = at.saturating_add(arguments);
        let arguments = Span { start: at, end: middle };
        let environment = Span { start: middle, end: middle.saturating_add(environment) };
        Ok(Measures { size, resident, code, data, stack, heap, arguments, environment })
    }

    /// `range` にファイルを映した所があるか。
    ///
    /// # 契約
    /// - 後: あれば真 @test(uring::rings_use_registered_buffers_like_linux)
    pub(crate) fn maps_files(&self, range: &std::ops::Range<u64>) -> bool {
        self.layout.backings.split(range).iter().any(|piece| piece.backing.is_some())
    }

    /// ゲストの `at` から `out` の長さだけ読む。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `End`
    /// - 後: 先頭から読めた長さ。利用者の番地の終わりを越える範囲なら 0。スタックの下に触れたら伸ばして続ける @test(sort_orders_like_linux)
    /// - 失敗: 変えうる out, self — 前の部分を読んだ後で止まる
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8]) -> Result<usize, End>)]
    pub(crate) fn copy_in(&mut self, at: u64, out: &mut [u8]) -> Result<usize, End> {
        if self.layout.abi.reaches(at, len64(out.len())) { Ok(self.demand().copy_in(at, out)?) } else { Ok(0) }
    }

    /// 引数の文字列のあった所の内容と、引数の並びのバイト数。内容は引数の先頭から環境の終わりまでで、触れられない番地があればその手前まで。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `End`
    /// - 後: 今のメモリの内容 (ゲストが書き換えていればその内容) @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — スタックを伸ばした後で止まる
    pub(crate) fn argument_strings(&mut self) -> Result<(Vec<u8>, usize), End> {
        let Strings { at, arguments, environment } = self.layout.strings;
        let mut area = vec![0; usize::try_from(arguments.saturating_add(environment)).map_err(|_| state("引数の並びが大きすぎる"))?];
        let read = self.copy_in(at, &mut area)?;
        area.truncate(read);
        Ok((area, usize::try_from(arguments).map_err(|_| state("引数の並びが大きすぎる"))?))
    }

    /// ゲストの `at` から `data` を書く。触れられない番地に当たれば、その前までの長さを返す。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害か kome の失敗なら `End`
    /// - 後: 先頭から書けた長さ。利用者の番地の終わりを越える範囲なら 0。スタックの下に触れたら伸ばして続ける @test(sort_orders_like_linux)
    /// - 失敗: 変えうる self — 前の部分を書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<usize, End>)]
    pub(crate) fn copy_out(&mut self, at: u64, data: &[u8]) -> Result<usize, End> {
        if self.layout.abi.reaches(at, len64(data.len())) { Ok(self.demand().copy_out(at, data)?) } else { Ok(0) }
    }

    /// ゲストの `at` に `data` を全部書けたか (シグナルの枠のように、一部でも書けなければ失敗のもの)。
    ///
    /// # 契約
    /// - 拒む: [`ProcessMemory::copy_out`] と同じ
    /// - 後: 全部書けたときだけ `true` @test(handlers_run_like_linux)
    /// - 失敗: 変えうる self — 前の部分を書いた後で止まる
    pub(crate) fn writes(&mut self, at: u64, data: &[u8]) -> Result<bool, End> {
        Ok(self.copy_out(at, data)? == data.len())
    }
}
