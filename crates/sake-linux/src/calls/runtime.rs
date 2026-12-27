//! C のランタイム (glibc) が始めに使うシステムコール: 乱数、資源の上限、名前、やり直せる区間。

use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::len64;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_linux_core::futex::{self, Deadline, Key, Operation, Order, Scope, Waiter, Waiters, Wake};
use sake_linux_core::time::span;
use kome::ProcessId;
use sake_guestmem::region::Region;

use crate::calls::time::Shape;
use crate::calls::{Outcome, SIGNAL_QUEUE, Service, TRANSFER_LIMIT, transfer};
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};
use crate::thread::NAME;

/// 全てのプロセスの futex の待ちの列と、起こす順。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Futexes {
    pub(crate) waiters: Waiters<ProcessId>,
    pub(crate) order: Order,
}

impl Futexes {
    /// 誰も待っていない列。起こす順は `order`。
    #[must_use]
    pub fn new(order: Order) -> Futexes {
        Futexes { waiters: Waiters::default(), order }
    }
}

/// 一度に作る乱数の長さ。
/// 一番大きい権限の番号 (CAP_CHECKPOINT_RESTORE)。
const LAST_CAPABILITY: u64 = 40;
const RANDOM_PIECE: usize = 4096;
/// getrandom の旗 (GRND_RANDOM・GRND_INSECURE) と、知っている旗の全て。
const RANDOM: u32 = 2;
const INSECURE: u32 = 4;
const RANDOM_FLAGS: u32 = 7;
/// 上限が無い (RLIM64_INFINITY)。
const UNLIMITED: u64 = u64::MAX;
/// スレッドの番号の上限 (PID_MAX_LIMIT)。
const PROCESS_LIMIT: u32 = 4 * 1024 * 1024;
/// 届けを取り消す旗 (RSEQ_FLAG_UNREGISTER)。
const UNREGISTER: u32 = 1;
/// 届ける並びの中の、CPU の番号 (cpu_id_start・cpu_id)、区間の番地 (rseq_cs)、まとまりの番号 (node_id・mm_cid) の場所。
const CPU_AT: u64 = 0;
const SECTION_AT: u64 = 8;
const NODE_AT: u64 = 20;

/// 資源 `resource` の、今の上限と上げられる上限。
///
/// # 契約
/// - 拒む: 無い資源なら `None`
/// - 後: 版 [`crate::calls::RELEASE`] の、メモリが 4 GiB の機械の既定の値 @test(runtime_calls_match_linux)
///
/// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
const fn limit(resource: u32) -> Option<(u64, u64)> {
    match resource {
        // CPU の時間、ファイルの大きさ、データ、置いている大きさ、番地の範囲、ファイルの鍵、実時間の CPU の時間。
        0..=2 | 5 | 9 | 10 | 15 => Some((UNLIMITED, UNLIMITED)),
        // スタック。
        3 => Some((8 * 1024 * 1024, UNLIMITED)),
        // コア。
        4 => Some((0, UNLIMITED)),
        // プロセスの数、待っているシグナルの数。
        6 | 11 => Some((SIGNAL_QUEUE, SIGNAL_QUEUE)),
        // 記述子の数。
        7 => Some((1024, 4096)),
        // 留めるメモリ。
        8 => Some((8 * 1024 * 1024, 8 * 1024 * 1024)),
        // 伝言の待ち行列。
        12 => Some((819_200, 819_200)),
        // 優先度。
        13 | 14 => Some((0, 0)),
        _ => None,
    }
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// getrandom(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か、並べられない旗なら EINVAL、1 バイトも書けなければ EFAULT、ホストが乱数を作れなければ `End::Host`
    /// - 後: `at` から書けた長さ (`len` まで) の乱数 @test(runtime_calls_match_linux)
    /// - 変える: self.input, self.memory
    /// - 失敗: 変えうる self.input, self.memory — 乱数を受け取った後で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u32) -> Result<u64, Failure>)]
    pub(super) fn random(&mut self, at: u64, len: u64, flags: u32) -> Result<u64, Failure> {
        if flags & !RANDOM_FLAGS != 0 || flags & (RANDOM | INSECURE) == RANDOM | INSECURE {
            return Err(Errno::Invalid.into());
        }
        let len = len.min(u64::from(TRANSFER_LIMIT));
        if !self.abi.reaches(at, len) {
            return Err(Errno::BadAddress.into());
        }
        let wanted = transfer(len);
        let mut done = 0usize;
        while done < wanted {
            let mut piece = [0; RANDOM_PIECE];
            let piece = piece.get_mut(..wanted.saturating_sub(done).min(RANDOM_PIECE)).ok_or_else(|| state("乱数の塊の長さ"))?;
            self.input.random(piece).map_err(|error| Failure::End(End::Host(error)))?;
            let copied = self.memory.copy_out(at.saturating_add(len64(done)), piece)?;
            done = done.saturating_add(copied);
            if copied < piece.len() {
                break;
            }
        }
        if done == 0 && wanted > 0 {
            return Err(Errno::BadAddress.into());
        }
        Ok(len64(done))
    }

    /// futex(2)。待つ呼び出しは列に並び、起こされるか、期限が過ぎるか、シグナルが中断するまで進まない ([`Waits`])。
    ///
    /// # 契約
    /// - 拒む: 無い命令は ENOSYS、印の 0、4 の倍数でない番地、誤った期限は EINVAL、触れられない番地と期限は EFAULT、
    ///   値が違う待ちは EAGAIN、期限が過ぎれば ETIMEDOUT。待ちの列の付け替えと、優先度を渡す鍵は扱わない使い方
    /// - 後: 待つ命令は起こされれば 0、起こす命令は起こした数 @test(processes_behave_like_linux)
    /// - 変える: self.memory, self.futexes, self.host
    /// - 失敗: 変えうる self.memory, self.futexes — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u32, u32, u64, u32, Shape) -> Result<u64, Failure>)]
    pub(super) fn futex(&mut self, at: u64, op: u32, value: u32, timeout: u64, bitset: u32, shape: Shape) -> Result<u64, Failure> {
        let operation = futex::operation(op, bitset)?;
        let who = self.thread.identity().process;
        // (続きの呼び出しは、列に並んだ後。番地も値も読み直さない)
        if let Some(waits) = self.resumed {
            return self.parked(who, waits);
        }
        let asked = match operation {
            Operation::Wait { .. } => self.asked_time(timeout, shape)?,
            Operation::Wake { .. } | Operation::Other => None,
        };
        if !at.is_multiple_of(4) {
            return Err(Errno::Invalid.into());
        }
        if !self.abi.reaches(at, 4) {
            return Err(Errno::BadAddress.into());
        }
        match operation {
            Operation::Wake { private: true, bitset } => Ok(self.wake(Key { scope: Scope::Private(self.space), address: at }, Wake { wanted: value, bitset })),
            Operation::Wake { private: false, bitset } => {
                self.word(at)?;
                Ok(self.wake(self.shared_key(at), Wake { wanted: value, bitset }))
            }
            Operation::Wait { private, bitset, deadline } => {
                if self.word(at)? != value {
                    return Err(Errno::Again.into());
                }
                let length = asked.map(|asked| match deadline {
                    Deadline::Length => asked,
                    Deadline::Monotonic => self.ahead(asked, false),
                    Deadline::Realtime => self.ahead(asked, true),
                });
                let now = self.host.now().nanos();
                let until = match length {
                    Some(length) => self.deadline(Some(length.min(u64::MAX.saturating_sub(now)))),
                    None => None,
                };
                if let Some(until) = until {
                    if until.nanos() <= now {
                        return Err(Errno::TimedOut.into());
                    }
                    // (起こすプロセスが無ければ、期限まで眠るだけ)
                    if !self.others {
                        self.host.sleep_until(until);
                        return Err(Errno::TimedOut.into());
                    }
                }
                let key = if private { Key { scope: Scope::Private(self.space), address: at } } else { self.shared_key(at) };
                self.futexes.waiters.wait(key, Waiter { who, bitset });
                Err(Failure::Waits(Waits { case: Case::EndlessFutex, done: 0, until, input: false, opened: None }))
            }
            Operation::Other => Err(Failure::Unsupported(Case::Futex)),
        }
    }

    /// 期限の欄 `at` の時間のナノ秒の数。番地が 0 なら `None`。読めなければ EFAULT、正しくない時間なら EINVAL。
    fn asked_time(&mut self, at: u64, shape: Shape) -> Result<Option<u64>, Failure> {
        let Some(bytes) = self.given(at, shape.size(self.abi))? else { return Ok(None) };
        Ok(Some(span(shape.pair(self.abi, &bytes))?))
    }

    /// 列に並んだ `who` の呼び出しの続き。
    fn parked(&mut self, who: u32, waits: Waits) -> Result<u64, Failure> {
        if !self.futexes.waiters.holds(who) {
            return Ok(0);
        }
        if waits.until.is_some_and(|until| self.host.now() >= until) {
            self.futexes.waiters.leave(who);
            return Err(Errno::TimedOut.into());
        }
        Err(Failure::Waits(waits))
    }

    /// `at` の 4 バイトの語。
    fn word(&mut self, at: u64) -> Result<u32, Failure> {
        let mut word = [0; 4];
        if self.memory.copy_in(at, &mut word)? < word.len() {
            return Err(Errno::BadAddress.into());
        }
        Ok(u32::from_le_bytes(word))
    }

    /// 旗の無い命令の `at` の列の鍵。
    fn shared_key(&self, at: u64) -> Key<ProcessId> {
        let scope = match self.memory.layout.shared_at(at) {
            Some(mapping) => Scope::Object { maker: mapping.maker, number: mapping.number },
            None => Scope::Space(self.space),
        };
        Key { scope, address: at }
    }

    /// `key` の列の待ち手を起こし、起こした数を返す。
    fn wake(&mut self, key: Key<ProcessId>, wake: Wake) -> u64 {
        let Futexes { waiters, order } = &mut *self.futexes;
        waiters.wake(key, wake, order).into()
    }

    /// getrlimit(2)。`most` は `long` の欄で表す最大。
    ///
    /// # 契約
    /// - 拒む: 無い資源なら EINVAL、書けない番地なら EFAULT
    /// - 後: `at` に、今の上限と上げられる上限。`most` より大きければ `most` @test(runtime_calls_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn limit(&mut self, resource: u32, at: u64, most: u64) -> Result<u64, Failure> {
        let (now, highest) = limit(resource).ok_or(Errno::Invalid)?;
        let bytes = self.abi.encode(&[now.min(most), highest.min(most)]);
        if self.memory.copy_out(at, &bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// prlimit64(2)。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、無いプロセスなら ESRCH、無い資源なら EINVAL。上限を替えるか、他のプロセスの上限は扱わない使い方
    /// - 後: `old` があれば、そこに今の上限と上げられる上限 @test(runtime_calls_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばすか前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u64, u64) -> Result<u64, Failure>)]
    pub(super) fn limits(&mut self, process: u32, resource: u32, new: u64, old: u64) -> Result<u64, Failure> {
        let new = self.given(new, 16)?;
        if process > PROCESS_LIMIT {
            return Err(Errno::NoProcess.into());
        }
        if process != 0 && process != self.thread.identity().process {
            return Err(Failure::Unsupported(Case::OtherProcess));
        }
        let (now, highest) = limit(resource).ok_or(Errno::Invalid)?;
        if new.is_some() {
            return Err(Failure::Unsupported(Case::ChangeLimit));
        }
        self.give(old, &[now.to_le_bytes(), highest.to_le_bytes()].concat())
    }

    /// getresuid(2) と getresgid(2)。実・実効・保存の識別はどれも `id`。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT
    /// - 後: `at` の三つの番地へ順に `id` を書く @test(runtime_calls_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の番地を書いた後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, _, &[u8]) -> Result<u64, Failure>)]
    pub(super) fn triple(&mut self, at: [u64; 3], id: &[u8]) -> Result<u64, Failure> {
        for address in at {
            if self.memory.copy_out(address, id)? < id.len() {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(0)
    }

    /// prctl(2)。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、無い権限の番号なら EINVAL、他の命令は扱わない使い方
    /// - 後: 命令 15 は `at` の文字列を名前にし、命令 16 は名前の 16 バイトを `at` へ書く。命令 23 は、ある権限なら 1 @test(runtime_calls_match_linux)
    /// - 変える: self.memory, self.thread
    /// - 失敗: 変えうる self.memory — スタックを伸ばすか前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u64) -> Result<u64, Failure>)]
    pub(super) fn process_control(&mut self, command: u32, at: u64) -> Result<u64, Failure> {
        match command {
            // PR_SET_NAME。
            15 => {
                let mut text = [0; NAME - 1];
                let copied = self.memory.copy_in(at, &mut text)?;
                let read = text.get(..copied).ok_or_else(|| state("読めた名前の長さ"))?;
                let name = read.split(|byte| *byte == 0).next().absent(Absent::Empty, &[]);
                // 終わりの 0 か 15 バイト目より先に、触れられない番地に当たった。
                if name.len() == copied && copied < text.len() {
                    return Err(Errno::BadAddress.into());
                }
                self.thread.rename(name);
                Ok(0)
            }
            // PR_GET_NAME。
            16 => if self.memory.copy_out(at, &self.thread.name())? < NAME { Err(Errno::BadAddress.into()) } else { Ok(0) },
            // PR_CAPBSET_READ。普通のプロセスの境界の集まりには全ての権限があり、無い番号は EINVAL (libcap が始めに調べる)。
            23 => if at <= LAST_CAPABILITY { Ok(1) } else { Err(Errno::Invalid.into()) },
            _ => Err(Failure::Unsupported(Case::ProcessControl)),
        }
    }

    /// rseq(2)。CPU は一つで、区間の途中で他へ移ることは無い。
    ///
    /// # 契約
    /// - 拒む: [`crate::thread::Thread`] が断ればその理由。取り消すときに触れられない番地なら EFAULT。区間の番地を入れたまま届けるのは扱わない使い方
    /// - 後: 届ければ、並びに CPU の番号 0 を書く。書けなければ SIGSEGV で終わる。取り消せば、番号の無い印を書く @test(runtime_calls_match_linux)
    /// - 変える: self.memory, self.thread
    /// - 失敗: 変えうる self.memory, self.thread — 届けた後で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64, u32, u32, u32) -> Result<Outcome, Failure>)]
    pub(super) fn restartable(&mut self, at: u64, len: u32, flags: u32, signature: u32) -> Result<Outcome, Failure> {
        if flags == UNREGISTER {
            self.thread.registered(at, len, signature)?;
            if !self.number(at, u32::MAX)? {
                return Err(Errno::BadAddress.into());
            }
            self.thread.unregister();
            return Ok(Outcome::Answer(0));
        }
        self.thread.register(at, len, flags, signature)?;
        let mut section = [0; 8];
        if self.memory.copy_in(at.wrapping_add(SECTION_AT), &mut section)? < section.len() {
            return Ok(Outcome::Killed(Signal::SEGMENTATION));
        }
        if section != [0; 8] {
            return Err(Failure::Unsupported(Case::ActiveSection));
        }
        Ok(if self.number(at, 0)? { Outcome::Answer(0) } else { Outcome::Killed(Signal::SEGMENTATION) })
    }

    /// `at` の届けた並びに、CPU の番号 `cpu` とまとまりの番号 0 を書き、書けたかを返す。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 始めの番号は 0、今の番号は `cpu`、まとまりの番号は 0。触れられない番地なら偽 @test(runtime_calls_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (届けた並びの番地)
    #[flux_rs::spec(fn(&mut Self, u64, u32) -> Result<bool, Failure>)]
    fn number(&mut self, at: u64, cpu: u32) -> Result<bool, Failure> {
        let cpus = u64::from(cpu).wrapping_shl(32).to_le_bytes();
        Ok(self.memory.copy_out(at.wrapping_add(CPU_AT), &cpus)? == 8 && self.memory.copy_out(at.wrapping_add(NODE_AT), &[0; 8])? == 8)
    }
}
