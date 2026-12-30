//! ゲストのメモリの内容と、基準のアクセス経路。
//!
//! 範囲・対応・権限は kome が持ち、内容のバイト列はここ ([`Backings`]) が持つ。全ての実体は、実行器が
//! 用意した一続きの領域 ([`Region`]) の中の、kome の [`LinearLayout`] が決めた重ならない位置に置く
//! (翻訳したブロックの速い経路が、同じ領域を直に読み書きする)。
//! [`Memory`] は、アクセスのたびに [`kome::Kernel::translate`] で実体の中の位置を引く。
//! 一度のアクセスは、範囲の全部が成功するか、何も変えずに失敗するかのどちらかである。

use sake_num::Clamped;
use sake_ordered::BTreeMap;

use kome::{Access, BackingId, CodePages, GuestRange, Kernel, LinearLayout, MapGen, MapSource, MemFaultKind, PageSize, ProcessId, Prot, SpaceObserver};
use sake_cpu::exec::{self, Bus, Cause, MemFault};
use sake_isa::Addr64;

use sake_guestmem::backing::MapId;
use sake_guestmem::region::{Region, RegionFull};

use crate::copies::Copies;
use crate::guest::{Va, len64};

mod fetch;
mod untouched;
mod table;
mod through;
pub use self::through::wanted;
mod strings;
mod tlbs;
mod pieces;
mod wide;
mod backing;
mod privatize;
mod copied;
mod saved;
pub use self::saved::{RestoreError, SavedBackings};
use self::pieces::pieces_of;
use self::tlbs::Tlbs;
use self::wide::{narrow, wide};

use sake_guestmem::PAGE_BITS;
mod backings;
pub use backings::{Backings, OutOfHostMemory, Reclaimed, UnknownBacking};
use backings::{PAGE_LAST, PAGE, Content};
mod broken;
pub use broken::MemoryBroken;
mod walk;

/// 一つのプロセスのメモリへのアクセス。
pub struct Memory<'a> {
    kernel: &'a Kernel,
    process: ProcessId,
    backings: &'a mut Backings,
    region: &'a mut dyn Region,
    /// 領域の先頭の、翻訳したブロックの記憶の中の番地 (ブロックを動かす実行器のときだけ。速い経路が使う)。
    blocks: Option<u32>,
    /// コードの頁を守る者: 実行器の実行の中なら、その実行の実行権 (kome は、他の実行があれば守らない)。
    by: kome::Translator<'a>,
    broken: Option<MemoryBroken>,
    /// 最後に失敗したゲストのアクセスの、kome から見た理由 (実行器の止まった理由として返す)。
    fault: Option<kome::MemFault>,
    /// 最初に触れた見張りのページのアドレス。Windows は見張りに一度触れると外すので、借りを返した後で
    /// 外す ([`crate::win::Env`] と実行の終わりの扱い)。
    guarded: Option<kome::GuestAddr>,
    /// 書き込み時の複製を見せたことのあるプロセスでの、書いた所と書く前の内容 (写してやり直す前に戻す)。
    journal: Option<Vec<privatize::Undo>>,
}

/// アクセスの向き。
enum Transfer<'a> {
    /// 権限の確認だけ。
    Probe,
    Load(&'a mut [u8]),
    Store(&'a [u8]),
}

impl<'a> Memory<'a> {
    /// `process` のメモリへの、実体の表 `backings` と内容の領域 `region` を通したアクセスを作る。
    ///
    /// # 契約
    /// - 後: `process` のメモリへの、障害も失敗も無いアクセス (`backings` と `region` を借りたまま返し、それらを通して書く) @test(accesses_are_whole_or_change_nothing)。`process` の速い経路の表は、`kernel` の今のアドレス空間と翻訳したコードの頁の集まりに合わせてある (アクセスの間は `kernel` を借りているので変わらない) @test(a_table_left_behind_by_another_process_never_writes_to_code_after_a_full_discard) @test(a_change_the_table_was_not_told_about_is_dropped_before_the_next_access)
    pub fn new(kernel: &'a Kernel, process: ProcessId, backings: &'a mut Backings, region: &'a mut dyn Region) -> Memory<'a> {
        let Backings { tlbs, code, .. } = &mut *backings;
        tlbs.sync(kernel, process, code);
        let journal = backings.copying.contains(&process).then(Vec::new);
        Memory { kernel, process, backings, region, blocks: None, by: kome::Translator::Idle, fault: None, broken: None, guarded: None, journal }
    }

    /// 翻訳したブロックに速い経路を開く: 領域の先頭の、ブロックの記憶の中の番地 `base` を覚える
    /// (`None` なら開かない)。領域はこのアクセスの間は伸びない (伸ばすのは互換層の実体の置き場で、
    /// 実行器の実行の外)。
    ///
    /// # 契約
    /// - 後: 速い経路の領域の先頭を `base` にしたアクセス @test(the_fast_path_opens_only_with_the_base_the_executor_gives)
    #[must_use]
    pub const fn with_blocks(mut self, base: Option<u32>) -> Self {
        self.blocks = base;
        self
    }

    /// このアクセスを、実行権 `permit` の実行の中のものにする。翻訳したコードの頁を守るとき、kome はその実行の
    /// 他に実行があれば拒む (実行の外のアクセスは、実行が一つでもあれば守れない)。
    ///
    /// # 契約
    /// - 前: `permit` は `process` のスレッドの、今貸し出されている実行権 @caller
    /// - 後: コードの頁を `permit` の実行の中から守るアクセス @test(code_is_protected_from_inside_the_run_that_translates_it)
    #[must_use]
    pub const fn in_run(mut self, permit: &'a kome::RunPermit) -> Self {
        self.by = kome::Translator::Run(permit);
        self
    }

    /// 経路そのものの障害が起きていれば、それを返す。起きたアクセスは fault として返っている。
    ///
    /// # 契約
    /// - 拒む: 経路の障害が起きていなければ `None` @test(accesses_are_whole_or_change_nothing)
    /// - 後: 最初に起きた経路の障害 @test(accesses_are_whole_or_change_nothing)
    #[must_use]
    pub const fn broken(&self) -> Option<MemoryBroken> {
        self.broken
    }

    /// 最後に失敗したゲストのアクセスの、kome から見た理由。
    ///
    /// # 契約
    /// - 拒む: ゲストのアクセスが失敗していなければ `None` @test(accesses_are_whole_or_change_nothing)
    /// - 後: 最後に失敗したアクセスの、kome から見た理由 @test(accesses_are_whole_or_change_nothing)
    #[must_use]
    pub const fn fault(&self) -> Option<kome::MemFault> {
        self.fault
    }

    /// このアクセスの間に最初に触れた見張りのページのアドレス (見張りはまだ外していない)。
    ///
    /// # 契約
    /// - 拒む: 見張りのページに触れていなければ `None` @test(sake::guests guard::the_default_host_matches_windows)
    /// - 後: 最初に見張りで止まったアクセスのアドレス @test(sake::guests guard::the_default_host_matches_windows)
    #[must_use]
    pub const fn guarded(&self) -> Option<kome::GuestAddr> {
        self.guarded
    }

    /// 先頭が `first` の頁に見えている実体の部分を (実体、実体の中の位置、バイト数) で順に `each` へ渡す。
    /// kome がこのプロセスを知らなければ失敗する。
    fn pieces<F: FnMut(BackingId, u64, u64)>(&self, first: u64, each: F) -> Result<(), kome::Error> {
        pieces_of(self.kernel, self.process, first, each)
    }

    /// 先頭が `first` の頁の全体が一つのマッピングで一つの実体の一続きの区間に見えていれば、その実体・位置・
    /// 権限。
    fn page_mapping(&self, first: u64) -> Option<MapId> {
        let last = first.saturating_add(PAGE_LAST);
        let mapping = self.kernel.mapping_at(self.process, kome::GuestAddr::new(first)).ok().flatten()?;
        let range = mapping.range();
        if range.last().get() < last {
            return None;
        }
        let kome::MapSource::Backing { backing, offset } = mapping.source() else { return None };
        let offset = offset.get().checked_add(first.checked_sub(range.start().get())?)?;
        let backing = (u64::from(backing.slot()) << 32) | u64::from(backing.generation());
        let prot = mapping.prot();
        let mut bits = 0u8;
        for (access, bit) in [(Access::Read, 1u8), (Access::Write, 2), (Access::Execute, 4)] {
            if prot.allows(access) {
                bits |= bit;
            }
        }
        Some(MapId::Page { backing, offset, prot: bits })
    }

    /// 経路の障害をまだ覚えていなければ覚え、そのアドレスの「無い」の fault を返す。
    #[flux_rs::spec(fn(&mut Self, MemoryBroken, Addr64, exec::Access) -> MemFault<Addr64>)]
    fn fail(&mut self, broken: MemoryBroken, addr: Addr64, access: exec::Access) -> MemFault<Addr64> {
        self.broken.get_or_insert(broken);
        MemFault { addr, access, cause: Cause::NotPresent }
    }

    /// `addr` から `out` の長さだけ読む。
    ///
    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか読めなければ fault (`out` は書かない) @test(accesses_are_whole_or_change_nothing)
    /// - 後: `out` の長さだけ読んだ (同じ実体の別名の頁も同じ内容) @test(accesses_are_whole_or_change_nothing)
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える。`out` は書かない @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 全てを確かめてから読む @test(accesses_are_whole_or_change_nothing)
    #[flux_rs::spec(fn(&mut Self, Va, &mut [u8]) -> Result<(), MemFault>)]
    pub fn read(&mut self, addr: Va, out: &mut [u8]) -> Result<(), MemFault> {
        if self.through_table::<u32>(u64::from(addr.get()), out.len(), Access::Read, &mut Transfer::Load(&mut *out)) {
            return Ok(());
        }
        self.walk(wide(addr.get()), out.len(), exec::Access::Read, Transfer::Probe).map_err(narrow)?;
        self.walk(wide(addr.get()), out.len(), exec::Access::Read, Transfer::Load(out)).map_err(narrow)?;
        self.remember::<u32>(u64::from(addr.get()), out.len(), false);
        Ok(())
    }

    /// `addr` から `data` を書く。
    ///
    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか書けなければ fault (何も書かない) @test(accesses_are_whole_or_change_nothing)
    /// - 後: `data` を全て書き、頁の書き込みを数えた @test(a_write_counts_exactly_when_it_reaches_a_watched_backing_page)
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える。内容は変えない @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 全てを確かめてから書く @test(accesses_are_whole_or_change_nothing)
    #[flux_rs::spec(fn(&mut Self, Va, &[u8]) -> Result<(), MemFault>)]
    pub fn write(&mut self, addr: Va, data: &[u8]) -> Result<(), MemFault> {
        if self.through_table::<u32>(u64::from(addr.get()), data.len(), Access::Write, &mut Transfer::Store(data)) {
            return Ok(());
        }
        self.walk(wide(addr.get()), data.len(), exec::Access::Write, Transfer::Probe).map_err(narrow)?;
        self.walk(wide(addr.get()), data.len(), exec::Access::Write, Transfer::Store(data)).map_err(narrow)?;
        self.remember::<u32>(u64::from(addr.get()), data.len(), true);
        Ok(())
    }

    /// 32 ビットの値を読む。
    ///
    /// # 契約
    /// - 拒む: `read` と同じ @test(accesses_are_whole_or_change_nothing)
    /// - 後: 4 バイトを小さい端から読んだ値 @test(accesses_are_whole_or_change_nothing)
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    #[flux_rs::spec(fn(&mut Self, Va) -> Result<u32, MemFault>)]
    pub fn read_u32(&mut self, addr: Va) -> Result<u32, MemFault> {
        let mut bytes = [0; 4];
        self.read(addr, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// 32 ビットの値を書く。
    ///
    /// # 契約
    /// - 拒む: `write` と同じ @test(accesses_are_whole_or_change_nothing)
    /// - 後: 値を小さい端から 4 バイト書いた @test(accesses_are_whole_or_change_nothing)
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える。内容は変えない @test(accesses_are_whole_or_change_nothing)
    #[flux_rs::spec(fn(&mut Self, Va, u32) -> Result<(), MemFault>)]
    pub fn write_u32(&mut self, addr: Va, value: u32) -> Result<(), MemFault> {
        self.write(addr, &value.to_le_bytes())
    }
}

