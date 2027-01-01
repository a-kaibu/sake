//! 実行の設定、進み具合と終わり方、一歩の中で使うもの。

use crate::thread::Departure;
use kome::Instant;
use super::*;
use crate::mman::Opened;

/// 実行の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 実行する命令の数の上限。
    pub step_limit: u64,
    /// kome の資源の上限。
    pub limits: Limits,
    /// mmap で置ける最も低い番地 (vm.mmap_min_addr)。無ければ [`Abi::lowest`]。
    pub lowest: Option<u64>,
    /// 順番を替えるまでに、一つのプロセスが実行する命令の数 (0 は 1 と同じ)。
    pub slice: u64,
    /// 標準入力かホストの相手 (`Files::host_listen`) を待つときに、ホストで待たずに呼ぶ側へ戻る ([`Progress::Waiting`])。
    /// 同じ順番の中に、他の実行かホストの相手があるときに真にする。
    pub yields: bool,
    /// futex の同じ列の待ち手を起こす順。
    pub order: Order,
    /// 順番を替えるときに、次に進めるスレッドを選ぶ順。[`Order::Arrival`] は番号の順に回す。
    pub turns: Order,
}

impl Default for Options {
    /// マッピングの数は Linux の既定 (vm.max_map_count) と同じ。
    fn default() -> Options {
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT.with_mappings(65_530).with_backings(65_530), lowest: None, slice: SLICE, yields: false, order: Order::Arrival, turns: Order::Arrival }
    }
}

/// 一回の実行権で進めた結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// 続けられる。
    Ran,
    /// 全てのプロセスが待っていて、標準入力が届くか終わるか、ホストの相手が答えるまで進めない ([`Options::yields`] のときだけ)。
    Waiting,
    /// 全てのプロセスが待っていて、ホストの相手が答えなければ、この時刻まで何も起きない ([`Options::yields`] で、ホストの相手を
    /// 待ち受けるときだけ)。呼ぶ側は相手の分を運び、運ぶものが無ければこの時刻まで待ってから進める。
    Dozing(Instant),
    /// 全てのプロセスが終わった。値は始めのプロセスの終わり方。
    Over(End),
}

/// 実行の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// 終わり方。
    pub end: End,
    /// 実行した命令の数。
    pub steps: u64,
    /// 同時に置いていたゲストの内容のバイト数の最大。
    pub peak_guest_bytes: u64,
}

/// ホストの時計の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Clocks {
    /// 起動からの時間 (ナノ秒)。
    pub(super) uptime: u64,
    /// 起動した時刻 (1970 年からの秒)。
    pub(super) booted: u64,
}

/// `host` の今の時計。
pub(super) fn clocks<H: Clock>(host: &mut H) -> Clocks {
    let uptime = host.now().nanos();
    let booted = since_1970(host.wall()).seconds.saturating_sub(uptime / 1_000_000_000);
    Clocks { uptime, booted }
}

/// アドレス空間の内容と、空間ごとの区画。同じ空間を使うプロセスは、同じ区画を見る。
pub(crate) struct Memories<'a, R> {
    pub(crate) spaces: &'a mut Spaces<R>,
    pub(crate) layouts: &'a mut BTreeMap<ProcessId, Layout>,
    /// 手放した空間が、ファイルを映す所に書いてまだ戻していないページ。
    pub(crate) orphans: Vec<crate::mman::Written>,
}

impl<R: sake_guestmem::region::Region> Memories<'_, R> {
    /// 空間 `process` のメモリ。
    pub(super) fn of(&mut self, process: ProcessId) -> Result<ProcessMemory<'_, R>, End> {
        let layout = self.layouts.get_mut(&process).ok_or(state("区画の無いアドレス空間"))?;
        Ok(ProcessMemory { space: self.spaces.of(process), layout })
    }

    /// 全ての空間の、ファイルを映す所に書いたページを取り出す。
    pub(crate) fn take_written(&mut self, after: Opened) -> Result<Vec<crate::mman::Written>, End> {
        let mut written = std::mem::take(&mut self.orphans);
        for (process, layout) in self.layouts.iter_mut() {
            let mut memory = ProcessMemory { space: self.spaces.of(*process), layout };
            memory.take_written(&mut written, after).map_err(|_| state("映す所の権限を戻せない"))?;
        }
        Ok(written)
    }

    /// 全ての空間で、長さの変わったファイル `lengths` (内容を持つものの番号と長さ) を映す所を置き直す。
    pub(crate) fn resize_views(&mut self, lengths: &[(u32, u64)]) -> Result<(), End> {
        for (process, layout) in self.layouts.iter_mut() {
            let mut memory = ProcessMemory { space: self.spaces.of(*process), layout };
            for (object, length) in lengths {
                memory.resize_views(*object, *length).map_err(|_| state("映す所を置き直せない"))?;
            }
        }
        Ok(())
    }

    /// 空間 `process` を、その区画と一緒に手放す。
    pub(super) fn finish(&mut self, process: ProcessId) -> Result<(), End> {
        let mut orphans = std::mem::take(&mut self.orphans);
        self.of(process)?.take_written(&mut orphans, Opened::Closed).map_err(|_| state("映す所の権限を戻せない"))?;
        self.orphans = orphans;
        self.layouts.remove(&process);
        // (残る空間も持つ写したファイルかを、数え直す)
        for layout in self.layouts.values_mut() {
            layout.unmapped();
        }
        Ok(self.spaces.of(process).finish()?)
    }
}

/// 一回の実行権で進めた結果。
pub(super) enum Step {
    /// 続けられる。
    Again,
    /// 子の終わりを待つ。
    Wait(Await),
    /// 作った子がメモリを手放すのを待つ。
    Suspend,
    /// 他のプロセスが進んでから、呼び出しを続ける。
    Block(Pending),
    /// プロセスが終わった。
    Over(End),
    /// スレッドが終わった。
    Left(Departure),
    /// このシグナルで止まった。
    Halt(Signal),
    /// 追う側を待って止まった。
    Traced(sake_linux_core::ptrace::Stop),
}
