//! C のランタイム (glibc) が始めに使うシステムコール: 乱数、資源の上限、名前、やり直せる区間、パイプの間の sendfile。

use sake::guest::host_len;
use sake::host::{Clock, Console, Control};
use sake_guestmem::region::Region;

use crate::calls::{Outcome, Service, TRANSFER_LIMIT, direction, output};
use crate::end::{Case, End, Signal, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Direction, Failure};
use crate::thread::NAME;

/// 一度に作る乱数の長さ。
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
const CPU_AT: u32 = 0;
const SECTION_AT: u32 = 8;
const NODE_AT: u32 = 20;

/// 資源 `resource` の、今の上限と上げられる上限。
///
/// # 契約
/// - 拒む: 無い資源なら `None`
/// - 後: 版 [`crate::calls::RELEASE`] の、メモリが 4 GiB の機械の既定の値 @test(runtime_calls_match_linux)
///
/// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
#[flux_rs::spec(fn(u32) -> Option<(u64, u64)>)]
const fn limit(resource: u32) -> Option<(u64, u64)> {
    match resource {
        // CPU の時間、ファイルの大きさ、データ、置いている大きさ、番地の範囲、ファイルの鍵、実時間の CPU の時間。
        0..=2 | 5 | 9 | 10 | 15 => Some((UNLIMITED, UNLIMITED)),
        // スタック。
        3 => Some((8 * 1024 * 1024, UNLIMITED)),
        // コア。
        4 => Some((0, UNLIMITED)),
        // プロセスの数、待っているシグナルの数。
        6 | 11 => Some((16_384, 16_384)),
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

/// 32 ビットの欄に収めた上限の並び。
///
/// # 契約
/// - 後: 今の上限と上げられる上限。`most` より大きければ `most` @test(runtime_calls_match_linux)
///
/// 篩型で絞らない: 上限はどの値でも (小さい方を取るだけ)
#[flux_rs::spec(fn((u64, u64), u32) -> [u8; 8])]
fn narrowed((now, highest): (u64, u64), most: u32) -> [u8; 8] {
    let [a, b, c, d, ..] = now.min(u64::from(most)).to_le_bytes();
    let [e, f, g, h, ..] = highest.min(u64::from(most)).to_le_bytes();
    [a, b, c, d, e, f, g, h]
}

impl<R: Region, H: Clock + Console + Control, I: Input> Service<'_, R, H, I> {
    /// getrandom(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗か、並べられない旗なら EINVAL、1 バイトも書けなければ EFAULT、ホストが乱数を作れなければ `End::Host`
    /// - 後: `at` から書けた長さ (`len` まで) の乱数 @test(runtime_calls_match_linux)
    /// - 変える: self.input, self.memory
    /// - 失敗: 変えうる self.input, self.memory — 乱数を受け取った後で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn random(&mut self, at: u32, len: u32, flags: u32) -> Result<u32, Failure> {
        if flags & !RANDOM_FLAGS != 0 || flags & (RANDOM | INSECURE) == RANDOM | INSECURE {
            return Err(Errno::Invalid.into());
        }
        let wanted = host_len(len.min(TRANSFER_LIMIT));
        let mut done = 0usize;
        while done < wanted {
            let mut piece = [0; RANDOM_PIECE];
            let piece = piece.get_mut(..wanted.saturating_sub(done).min(RANDOM_PIECE)).unwrap_or(&mut []);
            self.input.random(piece).map_err(|error| Failure::End(End::Host(error)))?;
            let step = u32::try_from(done).map_err(|_| state("上限を超えた乱数"))?;
            // 32 ビットの番地の終わりを越えた所には書けない。
            let copied = match at.checked_add(step) {
                Some(at) => self.memory.copy_out(at, piece)?,
                None => 0,
            };
            done = done.saturating_add(copied);
            if copied < piece.len() {
                break;
            }
        }
        if done == 0 && wanted > 0 {
            return Err(Errno::BadAddress.into());
        }
        u32::try_from(done).map_err(|_| state("上限を超えた乱数").into())
    }

    /// getrlimit(2)。`most` は 32 ビットの欄で表す最大。
    ///
    /// # 契約
    /// - 拒む: 無い資源なら EINVAL、書けない番地なら EFAULT
    /// - 後: `at` に、今の上限と上げられる上限 @test(runtime_calls_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn limit(&mut self, resource: u32, at: u32, most: u32) -> Result<u32, Failure> {
        let limit = limit(resource).ok_or(Errno::Invalid)?;
        if self.memory.copy_out(at, &narrowed(limit, most))? < 8 { Err(Errno::BadAddress.into()) } else { Ok(0) }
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
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn limits(&mut self, process: u32, resource: u32, new: u32, old: u32) -> Result<u32, Failure> {
        let new = self.given::<16>(new)?;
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

    /// prctl(2)。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、名前の読み書きでない命令は扱わない使い方
    /// - 後: 命令 15 は `at` の文字列を名前にし、命令 16 は名前の 16 バイトを `at` へ書く @test(runtime_calls_match_linux)
    /// - 変える: self.memory, self.thread
    /// - 失敗: 変えうる self.memory — スタックを伸ばすか前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<u32, Failure>)]
    pub(super) fn process_control(&mut self, command: u32, at: u32) -> Result<u32, Failure> {
        match command {
            // PR_SET_NAME。
            15 => {
                let mut text = [0; NAME - 1];
                let copied = self.memory.copy_in(at, &mut text)?;
                let read = text.get(..copied).unwrap_or(&text);
                let name = read.split(|byte| *byte == 0).next().unwrap_or(&[]);
                // 終わりの 0 か 15 バイト目より先に、触れられない番地に当たった。
                if name.len() == copied && copied < text.len() {
                    return Err(Errno::BadAddress.into());
                }
                self.thread.rename(name);
                Ok(0)
            }
            // PR_GET_NAME。
            16 => if self.memory.copy_out(at, &self.thread.name())? < NAME { Err(Errno::BadAddress.into()) } else { Ok(0) },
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
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32, u32) -> Result<Outcome, Failure>)]
    pub(super) fn restartable(&mut self, at: u32, len: u32, flags: u32, signature: u32) -> Result<Outcome, Failure> {
        if flags == UNREGISTER {
            self.thread.registered(at, len, signature)?;
            if !self.number(at, u32::MAX)? {
                return Err(Errno::BadAddress.into());
            }
            self.thread.unregister();
            return Ok(Outcome::Continue);
        }
        self.thread.register(at, len, flags, signature)?;
        let mut section = [0; 8];
        if self.memory.copy_in(at.wrapping_add(SECTION_AT), &mut section)? < section.len() {
            return Ok(Outcome::Killed(Signal::Segmentation));
        }
        if section != [0; 8] {
            return Err(Failure::Unsupported(Case::ActiveSection));
        }
        Ok(if self.number(at, 0)? { Outcome::Continue } else { Outcome::Killed(Signal::Segmentation) })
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
    #[flux_rs::spec(fn(&mut Self, u32, u32) -> Result<bool, Failure>)]
    fn number(&mut self, at: u32, cpu: u32) -> Result<bool, Failure> {
        let cpus = u64::from(cpu).wrapping_shl(32).to_le_bytes();
        Ok(self.memory.copy_out(at.wrapping_add(CPU_AT), &cpus)? == 8 && self.memory.copy_out(at.wrapping_add(NODE_AT), &[0; 8])? == 8)
    }

    /// sendfile(2)・sendfile64(2)。`offset` は読み始める位置の番地で、`wide` ならその欄は 64 ビット。
    ///
    /// # 契約
    /// - 拒む: 位置を読めなければ EFAULT、読めない記述子から・書けない記述子へなら EBADF、位置があれば ESPIPE (パイプに位置は無い)、パイプからなら EINVAL
    /// - 後: 標準入力はパイプなので、いつも断る @test(runtime_calls_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, u32, u32, bool) -> Result<u32, Failure>)]
    pub(super) fn send_file(&mut self, to: u32, from: u32, offset: u32, wide: bool) -> Result<u32, Failure> {
        if wide {
            self.given::<8>(offset)?;
        } else {
            self.given::<4>(offset)?;
        }
        if !matches!(direction(from), Some(Direction::Read)) {
            return Err(Errno::BadDescriptor.into());
        }
        if offset != 0 {
            return Err(Errno::NotSeekable.into());
        }
        output(to)?;
        Err(Errno::Invalid.into())
    }
}
