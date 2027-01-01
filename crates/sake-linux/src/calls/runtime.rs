//! C のランタイム (glibc) が始めに使うシステムコール: 乱数、資源の上限、名前、やり直せる区間。

use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::len64;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;

use crate::calls::{Outcome, Service, TRANSFER_LIMIT, transfer};
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use crate::thread::NAME;

mod waiting;

pub use self::waiting::Futexes;
pub(crate) use self::waiting::shared_key;

/// 一度に作る乱数の長さ。
/// 一番大きい権限の番号 (CAP_CHECKPOINT_RESTORE)。
/// prctl の PR_SET_PTRACER の番号。
const PTRACER: u32 = 0x5961_6d61;
const LAST_CAPABILITY: u64 = 40;
const RANDOM_PIECE: usize = 4096;
/// getrandom の旗 (GRND_RANDOM・GRND_INSECURE) と、知っている旗の全て。
const RANDOM: u32 = 2;
const INSECURE: u32 = 4;
const RANDOM_FLAGS: u32 = 7;
/// 上限が無い (RLIM64_INFINITY)。
/// 届けを取り消す旗 (RSEQ_FLAG_UNREGISTER)。
const UNREGISTER: u32 = 1;
/// 届ける並びの中の、CPU の番号 (cpu_id_start・cpu_id)、区間の番地 (rseq_cs)、まとまりの番号 (node_id・mm_cid) の場所。
const CPU_AT: u64 = 0;
const SECTION_AT: u64 = 8;
const NODE_AT: u64 = 20;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// getrandom(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か、並べられない旗なら EINVAL、1 バイトも書けなければ EFAULT、ホストが乱数を作れなければ `End::Host`
    /// - 後: `at` から書けた長さ (`len` まで) の乱数 @test(runtime_calls_match_linux)
    /// - 失敗: 変えうる self.input, self.memory — 乱数を受け取った後で止まる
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

    /// getresuid(2) と getresgid(2)。実・実効・保存の識別はどれも `id`。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT
    /// - 後: `at` の三つの番地へ順に `id` を書く @test(runtime_calls_match_linux)
    /// - 失敗: 変えうる self.memory — 前の番地を書いた後で断る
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
    /// - 失敗: 変えうる self.memory — スタックを伸ばすか前の部分を書いた後で断る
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
            // PR_GET_DUMPABLE。
            3 => Ok(u64::from(self.thread.credentials().dumpable)),
            // PR_SET_DUMPABLE。0 と 1 だけを受ける。
            4 => match at {
                0 | 1 => {
                    self.thread.dump(at == 1);
                    Ok(0)
                }
                _ => Err(Errno::Invalid.into()),
            },
            // PR_GET_NAME。
            16 => if self.memory.copy_out(at, &self.thread.name())? < NAME { Err(Errno::BadAddress.into()) } else { Ok(0) },
            // PR_SET_PTRACER は Yama のある Linux の命令で、sake には Yama が無い。
            PTRACER => Err(Errno::Invalid.into()),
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
    /// - 失敗: 変えうる self.memory, self.thread — 届けた後で止まる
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
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で止まる
    #[flux_rs::spec(fn(&mut Self, u64, u32) -> Result<bool, Failure>)]
    fn number(&mut self, at: u64, cpu: u32) -> Result<bool, Failure> {
        let cpus = u64::from(cpu).wrapping_shl(32).to_le_bytes();
        Ok(self.memory.copy_out(at.wrapping_add(CPU_AT), &cpus)? == 8 && self.memory.copy_out(at.wrapping_add(NODE_AT), &[0; 8])? == 8)
    }
}
