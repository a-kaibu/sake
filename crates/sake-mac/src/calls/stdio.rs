//! libSystem のホストを呼ぶ関数: stdio は引数をレジスタとスタックから読み、書くバイト列を作って記述子へ渡す。確保は匿名の
//! 対応づけを帳簿 ([`Heap`]) で分ける。
//!
//! 溜め方と確保の失敗と戻り値と errno は macOS の答え (kikizake の組 `dynamic`)。確かめていない形は対応範囲の外で止まる。


use sake_core::host::{Clock, Console, Written};
use sake_files::store::Store;
use sake_files::{Refusal, Shown};
use sake_guestmem::region::Region;
use sake_mac_core::format;
use sake_mac_core::heap::Heap;
use sake_ordered::BTreeMap;
use sake_mac_core::semaphore::Semaphore;
use sake_mac_core::locale::Locale;
use sake_mac_core::thread::Keys;
use sake_mac_core::threads::Threads;
use sake_macho::Template;
use sake_mac_core::stdio::{Buffer, Function};
use sake_mem::guest::len64;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

mod dispatch;
mod heap;
mod math;
mod sorting;
mod threads;
mod unwinding;
pub use threads::{Local, Spawned};
mod standard;
mod mutexes;
mod semaphores;
mod attributes;
mod utility;
mod directories;
pub(crate) mod images;
mod program;
mod process;
pub(crate) use process::{Kinship, Launch};
mod state;
use state::Done;
mod streams;
mod system;
mod runtime;
mod time;
pub(crate) use time::BOOTED;
mod variadic;


use super::{Messaging, OUTPUT, Outcome, PIECE, Service, Stop, errno, stamp, xmm};
use crate::dynamic::LIBRARY;
use crate::end::{Case, End, Unsupported};
use crate::transfer::{self, Sink};

/// C の `EOF`。
const EOF: u64 = 0xFFFF_FFFF;
/// 一つの文字列の長さの上限。
const LONGEST: usize = format::LIMIT;
/// 確保の errno (ENOMEM)。
const NO_MEMORY: u8 = 12;
/// 一つのプロセスの libSystem の状態。
#[derive(Debug, Default)]
pub struct Libc {
    pub(super) heap: Heap,
    held: Buffer,
    /// 標準出力と標準エラー出力の印。
    standard: standard::Standard,
    /// 標準出力の入れ物を作った (最初に書くとき)。
    made: bool,
    /// `FILE *` の値と、その記述子。
    streams: [(u64, u8); 2],
    /// `fopen`・`fdopen` の開いたストリーム。閉じた所は、次に開くものが使う (`exit` はこの順に書き出す)。
    opened: Vec<Option<streams::Stream>>,
    /// 標準入力の `FILE *` の値。
    input: u64,
    /// `atexit` の関数の番地。後に足したものから呼ぶ。
    handlers: Vec<u64>,
    /// 今のスレッドだけのもの。
    pub(crate) local: Local,
    /// 読み込んだ像。
    pub(crate) loaded: images::Loaded,
    /// 開いている `DIR`。
    listings: Vec<directories::Listing>,
    /// 作ったスレッド。
    threads: Threads,
    /// 実行ファイルの道 (`_NSGetExecutablePath` の答え)。
    pub(crate) executable: Vec<u8>,
    /// `dispatch_semaphore_create` の作った semaphore (番地ごと)。
    semaphores: BTreeMap<u64, Semaphore>,
    /// `pthread_key_create` の鍵と値。
    keys: Keys,
    /// `setlocale` の地域。
    locale: Locale,
    /// `setlocale` が名前を返す入れ物の番地。まだ呼んでいなければ 0。
    localized: u64,
    /// `rand` の最後の数。まだ呼んでいなければ 0。
    random: u32,
    /// `strerror` が文を返す入れ物の番地。まだ呼んでいなければ 0。
    described: u64,
    /// `syslog` を呼んだ。
    logged: bool,
    /// `gmtime_r` が `tm_zone` に指させる地域の名前の番地。まだ呼んでいなければ 0。
    zone: u64,
    /// `dirname` が親の名前を返す入れ物の番地。まだ呼んでいなければ 0。
    parent: u64,
    /// 実行ファイルのスレッドごとの変数の始まりの値。
    template: Option<Template>,
    /// 親と子の帳簿。
    pub(crate) kin: Kinship,
    /// libobjc を読み込むコマンドの、Objective-C のランタイムの状態。
    pub(super) messaging: Option<Messaging>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// 標準出力か標準エラー出力の記述子。
    Standard(i32),
    /// 開いたストリームの位置。
    Opened(usize),
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// libSystem のホストを呼ぶ関数 `number` を呼び、戻り値を RAX に置く。
    ///
    /// # 契約
    /// - 拒む: 知らない番号と、確かめていない形は `Unsupported` @test(sake-mac::stdio what_was_not_measured_stops)
    /// - 後: 溜めて書くバイト列・戻り値・errno は macOS と同じ @test(sake-mac::stdio printing_matches_the_model)
    /// - 後: 確保の失敗と `abort` は macOS と同じ @test(sake-mac::dynamic every_dynamic_file_ends_as_on_macos)
    pub(super) fn library_call(&mut self, cpu: &mut Cpu, number: u32) -> Result<Outcome, End> {
        let function = Function::from_number(number).ok_or(End::Unsupported(Unsupported::Call(number)))?;
        self.files.set_now(stamp(self.host.wall()));
        self.memory.settle(self.files)?;
        let answer = self.hosted(cpu, function);
        let answer = self.memory.follow(self.files).map_err(Stop::from).and(answer);
        match answer {
            Ok(Done::Value(value)) => {
                // (書き出しと確認は、呼んだ側の引数を残すため RAX だけを変える)
                cpu.set_reg(Reg::Rax, value);
                Ok(Outcome::Continue)
            }
            Ok(Done::Double(bits)) => {
                xmm::set_double(cpu, bits).ok_or(End::Unsupported(Unsupported::Use(number, Case::Address)))?;
                Ok(Outcome::Continue)
            }
            Ok(Done::Compare { at, left, right }) => {
                cpu.set_reg(Reg::Rax, at);
                cpu.set_reg(Reg::Rdi, left);
                cpu.set_reg(Reg::Rsi, right);
                Ok(Outcome::Continue)
            }
            Ok(Done::Call { at, args }) => {
                unwinding::call(cpu, at, args);
                Ok(Outcome::Continue)
            }
            Ok(Done::Enter(registers)) => {
                unwinding::enter(cpu, &registers);
                Ok(Outcome::Continue)
            }
            // (libSystem の `abort` から続ける。ハンドラがあれば呼ばれる)
            Ok(Done::Abort) => {
                cpu.rip = self.signals.abort;
                Ok(Outcome::Continue)
            }
            // (例外を起こす命令へ移る。ハンドラがあれば呼ばれる)
            Ok(Done::Trap) => {
                cpu.rip = self.signals.crash;
                Ok(Outcome::Continue)
            }
            Ok(Done::Spawn(spawned)) => {
                cpu.set_reg(Reg::Rax, 0);
                Ok(Outcome::Spawn(spawned))
            }
            Ok(Done::Blocked) | Err(Stop::Blocked) => Ok(Outcome::Blocked),
            Ok(Done::Launch) => Ok(Outcome::Launch),
            Ok(Done::Fork) => Ok(Outcome::Fork),
            Err(Stop::Sleeping(until)) => Ok(Outcome::Sleeping(until)),
            Ok(Done::Until(deadline)) => Ok(Outcome::Sleeping(deadline)),
            Ok(Done::Over) => Ok(Outcome::Over),
            Ok(Done::Yield) => {
                cpu.set_reg(Reg::Rax, 0);
                Ok(Outcome::Yield)
            }
            Ok(Done::Destroy { at, value }) => {
                cpu.set_reg(Reg::Rax, at);
                cpu.set_reg(Reg::Rdi, value);
                Ok(Outcome::Continue)
            }
            Err(Stop::Unmeasured(case)) => Err(End::Unsupported(Unsupported::Use(number, case))),
            Err(Stop::End(end)) => Err(end),
            // (番地や記述子の失敗が、呼び出しの途中で起きた形は確かめていない)
            Err(Stop::Errno(_)) => Err(End::Unsupported(Unsupported::Use(number, Case::Buffering))),
            // (標準入力がまだ届いていなければ、同じ呼び出しをやり直す。読めた分はストリームに残してある)
            Err(Stop::Wait) => Ok(Outcome::Wait),
        }
    }

    /// `at` からの、0 の手前まで (`most` バイトまで)。
    pub(super) fn string(&mut self, at: u64, most: usize) -> Result<Vec<u8>, Stop> {
        let mut text = Vec::new();
        while text.len() < most {
            let from = at.wrapping_add(len64(text.len()));
            // (頁の切れ目をまたがずに読み、0 の後ろの無い番地に触れない)
            let [low, high, ..] = from.to_le_bytes();
            let left = 0x1000_usize.saturating_sub(usize::from(u16::from_le_bytes([low, high]) & 0xFFF));
            let mut piece = vec![0; left.min(most.saturating_sub(text.len())).min(PIECE)];
            let asked = piece.len();
            let read = self.memory.copy_in(self.files, from, &mut piece)?;
            piece.truncate(read);
            if let Some(end) = piece.iter().position(|byte| *byte == 0) {
                piece.truncate(end);
                text.append(&mut piece);
                return Ok(text);
            }
            text.append(&mut piece);
            if read < asked {
                return Err(Stop::Unmeasured(Case::Address));
            }
        }
        Ok(text)
    }

    /// 0 で終わる文字列の全体。[`LONGEST`] より長ければ確かめていない。
    fn whole(&mut self, at: u64) -> Result<Vec<u8>, Stop> {
        let text = self.string(at, LONGEST)?;
        if text.len() < LONGEST { Ok(text) } else { Err(Stop::Unmeasured(Case::Format)) }
    }

    /// 記述子 `fd` へ `data` を書く。
    pub(super) fn emit(&mut self, fd: i32, data: &[u8]) -> Result<(), Stop> {
        let outside = self.outside(fd)?;
        let writes = self.files.opened(fd)?.access.writes();
        match transfer::sink(outside, None, writes, false)? {
            Sink::Host(stream) => {
                self.pipe.send(stamp(self.host.wall()));
                if self.host.write(stream, data).map_err(End::Host)? == Written::Unread {
                    return Err(self.broken_pipe());
                }
            }
            Sink::Here => match self.files.write(fd, data) {
                Err(sake_files::Failure::Refused(Refusal::NoReader) | sake_files::Failure::Unmeasured(sake_files::Case::NoReader)) => return Err(self.broken_pipe()),
                other => other?,
            },
            Sink::At(offset) => self.files.write_at(fd, data, offset)?,
        }
        Ok(())
    }

    /// ゲストの `at` へ `data` を全て書く。
    fn store(&mut self, at: u64, data: &[u8]) -> Result<(), Stop> {
        if self.memory.copy_out(self.files, at, data)? < data.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(())
    }

    /// ゲストの `errno` へ書く。
    fn set_errno(&mut self, value: u8) -> Result<(), Stop> {
        let at = LIBRARY.saturating_add(len64(sake_mac_core::libsystem::PAGE));
        let data = u32::from(value).to_le_bytes();
        if self.memory.copy_out(self.files, at, &data)? < data.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(())
    }

    /// 最初に標準出力へ書くとき、macOS は記述子の `fstat` で入れ物を決める。閉じていれば errno に EBADF が残る。
    fn prepare(&mut self) -> Result<(), Stop> {
        if self.libc.made {
            return Ok(());
        }
        self.libc.made = true;
        match self.outside(1) {
            Ok(Some(OUTPUT)) => Ok(()),
            // (`pipe` の作ったパイプは、始めの標準出力と同じ大きさのページで溜める)
            Ok(None) if matches!(self.files.stat_open(1), Ok(Shown::Pipe { .. })) => Ok(()),
            Ok(_) => Err(Stop::Unmeasured(Case::Buffering)),
            Err(Stop::Errno(error)) if error == errno(Refusal::BadDescriptor) => self.set_errno(error),
            Err(other) => Err(other),
        }
    }

    /// 記述子 `fd` の標準のストリームへ `data` (stdio の受け取る一つ分) を書く。標準出力は溜め、標準エラー出力はすぐに書く。
    pub(super) fn print_standard(&mut self, fd: i32, data: &[u8]) -> Result<(), Stop> {
        if fd != 1 {
            return self.emit(fd, data);
        }
        self.prepare()?;
        let out = self.libc.held.push(data);
        if out.is_empty() { Ok(()) } else { self.emit(1, &out) }
    }

    /// 溜めた分を書く。書けなければ errno を残して `EOF`。
    fn flush(&mut self) -> Result<u64, Stop> {
        let held = self.libc.held.take();
        if held.is_empty() {
            return Ok(0);
        }
        match self.emit(1, &held) {
            Ok(()) => Ok(0),
            Err(Stop::Errno(error)) => self.refused_output(1, error),
            Err(other) => Err(other),
        }
    }
}
