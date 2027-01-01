//! x86-64 の macOS のシステムコール: RAX の上の 8 ビットが種類 (2 が BSD)、下の 24 ビットが番号、引数は RDI・RSI・RDX・R10・R8・R9。
//! 成功なら CF が 0 で答えは RAX と RDX、失敗なら CF が 1 で RAX が errno になる。

use kome::Instant;
use sake_mac_core::identity;
use sake_core::host::{Clock, Console, WallClock};
use sake_cpu::Flags;
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{Files, Path, Refusal, Replace, Shown, Time};
use sake_guestmem::region::Region;
use sake_mac_core::objc;
use sake_mac_core::libsystem::PAGE;
use sake_mac_core::stdio::CLASS;
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use crate::dynamic::{APPLICATION_KIT, FRAMEWORKS, LIBRARY, OBJC};
use crate::end::{Case, End, Unsupported};
use crate::flags;
use crate::mman::{ProcessMemory, Request};

/// BSD のシステムコールの種類。
const BSD: u32 = 2 << 24;
/// RAX の中の番号。
const NUMBER: u32 = 0xFF_FFFF;
/// 引数で番号を渡すシステムコール (syscall)。
const INDIRECT: u32 = 0;
/// mmap の番号。引数が六つあるのはこれだけ。
const MAP: u32 = 197;
/// 一度に読み書きできる長さの上限。超えれば EINVAL。
const TRANSFER_MAX: u64 = 0x7FFF_FFFF;
/// ゲストのメモリを一度に写す長さ (バイト)。大きな長さを言われても、無い番地に当たるまでにしか用意しない。
const PIECE: usize = 0x1_0000;
/// 終わりの 0 を含む、名前の長さの上限。
const PATH_MAX: u64 = 1024;
/// 触れられない番地の errno (EFAULT)。
const BAD_ADDRESS: u8 = 14;
/// 番地に何も無いか、置けない errno (ENOMEM)。
const NO_MEMORY: u8 = 12;
/// 端末でない、または知らない命令の errno (ENOTTY)。
const NOT_TERMINAL: u8 = 25;
/// 始めたプロセスの親の番号 (launchd)。
const PARENT: u32 = 1;
/// `ioctl` の `FIOCLEX` と `FIONCLEX`。
const SET_CLOSE_ON_EXEC: u64 = 0x2000_6601;
const CLEAR_CLOSE_ON_EXEC: u64 = 0x2000_6602;
/// 端末の設定を聞く ioctl の命令 (TIOCGETA)。`isatty` はこれで端末かどうかを知る。
const TERMINAL_ATTRIBUTES: u64 = 0x4048_7413;
/// fcntl の命令のありうる番号。これより大きい番号は、どの版にも無い。
const COMMANDS: i32 = 200;

/// 標準入力の、ファイルの層で付ける番号 (`Files::attach` に渡す)。
pub const INPUT: u32 = 0;
/// 標準出力の番号。
pub const OUTPUT: u32 = 1;
/// 標準エラー出力の番号。
pub const ERROR: u32 = 2;

mod io;
mod messaging;
mod names;
mod switching;
use switching::{Asked, Current, Group};
mod outcome;
mod pipe;
mod poll;
mod signals;
mod socket;
mod stdio;
pub(crate) use stdio::images::Loaded;
mod stop;
mod xmm;
pub use stdio::{Libc, Local, Spawned};
pub use outcome::Outcome;
pub(crate) use stdio::BOOTED;
pub use signals::Signals;
pub(crate) use signals::Spread;
pub use pipe::StandardPipe;
use io::length;
use stop::{Stop, errno};
pub(crate) use messaging::Messaging;
/// 画面の操作を断った理由。
pub use sake_mac_core::appkit::views::Refused;

/// RAX と RDX の答え。
type Answer = Result<(u64, u64), Stop>;

/// 値の無い成功。
const DONE: (u64, u64) = (0, 0);

/// 引数の下の 32 ビットを、符号のある数として読む (C の int)。
///
/// # 契約
/// - 後: 下の 32 ビットの値 @test(every_call_answers_as_macos_did)
const fn int(value: u64) -> i32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

/// 引数の下の 16 ビット (権限)。
const fn mode(value: u64) -> u16 {
    let [a, b, ..] = value.to_le_bytes();
    u16::from_le_bytes([a, b])
}

/// 符号のある答え。
///
/// # 契約
/// - 後: 値を 64 ビットへ符号を保って広げた答え @test(every_call_answers_as_macos_did)
const fn signed(value: i64) -> (u64, u64) {
    (value.cast_unsigned(), 0)
}


/// 待つ呼び出しの、同じ呼び出しのやり直しへ持ち越すもの。
#[derive(Debug, Default)]
pub struct Pending {
    /// 外への待つ送りで、もう入れた長さ。
    pub sent: usize,
    /// `poll` と `select` の、待つ期限。
    pub until: Option<Instant>,
}

/// システムコールが使うもの。
pub struct Service<'a, R, S, H, I> {
    /// ゲストのメモリ。
    pub memory: ProcessMemory<'a, R>,
    /// ファイル。
    pub files: &'a mut Files<S>,
    /// ホスト。
    pub host: &'a mut H,
    /// 標準入力。
    pub input: &'a mut I,
    /// 標準入力のパイプの時刻。
    pub pipe: &'a mut StandardPipe,
    /// 動的リンクのコマンドの libSystem の状態。
    pub libc: &'a mut Libc,
    /// 待つ呼び出しの、やり直しへ持ち越すもの。
    pub pending: &'a mut Pending,
    /// シグナルの状態。
    pub signals: &'a mut Signals,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `cpu` の求めるシステムコールを処理し、答えを書く。
    ///
    /// # 契約
    /// - 拒む: 実装していない番号と、確かめていない使い方は `Unsupported`、ホストか kome の失敗なら `End` @test(sake-mac::calls calls::unknown_calls_stop_with_their_number)
    /// - 後: 終わるシステムコールなら終了コード、他は RAX・RDX・CF に答えを書いて続ける @test(every_call_answers_as_macos_did)
    /// - 失敗: 変えうる cpu, self — 処理の途中で止まる @test(sake-mac::calls calls::unknown_calls_stop_with_their_number)
    pub fn call(&mut self, cpu: &mut Cpu) -> Result<Outcome, End> {
        let mut arguments = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9].map(|reg| cpu.reg(reg));
        let asked = low32(cpu.reg(Reg::Rax));
        // (libSystem のホストを呼ぶ関数。頁の外の同じ番号は、知らないシステムコール)
        if asked & !NUMBER == CLASS && cpu.rip.wrapping_sub(LIBRARY) <= sake_mem::guest::len64(PAGE) {
            return self.library_call(cpu, asked);
        }
        // (libobjc と自前のフレームワークの頁の呼び出し)
        if asked & !NUMBER == objc::library::CLASS && [OBJC, FRAMEWORKS, APPLICATION_KIT].iter().any(|page| cpu.rip.wrapping_sub(*page) <= sake_mem::guest::len64(PAGE)) {
            return self.objc_call(cpu, asked);
        }
        let mut number = asked & NUMBER;
        if asked.saturating_sub(number) != BSD {
            return Err(End::Unsupported(Unsupported::Call(asked)));
        }
        if number == INDIRECT {
            let [first, a, b, c, d, e] = arguments;
            number = low32(first);
            if number == MAP {
                return Err(End::Unsupported(Unsupported::Use(number, Case::SixthArgument)));
            }
            arguments = [a, b, c, d, e, 0];
        }
        if number == 184 {
            return Ok(Outcome::Sigreturn);
        }
        if number == 1 {
            let [code, ..] = arguments[0].to_le_bytes();
            return Ok(Outcome::Exit(code));
        }
        self.files.set_now(stamp(self.host.wall()));
        self.memory.settle(self.files)?;
        let answer = self.answer(number, arguments);
        // (断られても、途中まで書いたことがある)
        let answer = self.memory.follow(self.files).map_err(Stop::from).and(answer);
        let (carry, first, second) = match answer {
            Ok((first, second)) => (0, first, second),
            // (失敗は RDX を変えない)
            Err(Stop::Wait) => return Ok(Outcome::Wait),
            Err(Stop::Errno(error)) => (Flags::CF, u64::from(error), cpu.reg(Reg::Rdx)),
            Err(Stop::Unmeasured(case)) => return Err(End::Unsupported(Unsupported::Use(number, case))),
            Err(Stop::End(end)) => return Err(end),
        };
        cpu.set_reg(Reg::Rax, first);
        cpu.set_reg(Reg::Rdx, second);
        cpu.flags = cpu.flags.with(sake_cpu::Masked { mask: Flags::CF, value: carry });
        Ok(Outcome::Continue)
    }

    /// 番号 `number` のシステムコールの答え。
    #[flux_rs::spec(fn(&mut Self, u32, [u64; 6]) -> Result<(u64, u64), Stop>)]
    fn answer(&mut self, number: u32, [a, b, c, d, e, f]: [u64; 6]) -> Answer {
        match number {
            3 => self.read(int(a), b, c, None),
            4 => self.write(int(a), b, c, None),
            29..=32 | 97 | 98 | 104..=106 | 118 | 133 | 134 => self.socket_call(number, [a, b, c, d, e, f]),
            93 => self.select(int(a), (b, c, d), e),
            230 => self.poll(a, b, int(c)),
            5 => {
                let how = flags::opening(low32(b), mode(c)).map_err(|refused| match refused {
                    flags::Refused::Direction => Stop::from(Refusal::Invalid),
                    flags::Refused::Unmeasured => Stop::Unmeasured(Case::Flags),
                })?;
                let path = self.text(a)?;
                Ok(signed(self.files.open(Path::here(&path), how)?.into()))
            }
            6 | 399 => Ok(self.files.close(int(a)).map(|()| DONE)?),
            9 => self.pair(a, b, |files, from, to| files.link(Path::here(from), true, Path::here(to))),
            10 => self.named(a, Files::unlink),
            12 => self.named(a, Files::enter),
            13 => Ok(self.files.enter_open(int(a)).map(|()| DONE)?),
            15 => self.named(a, |files, path| files.set_mode(path, mode(b))),
            // getpid(2)・getppid(2)・getuid(2)・geteuid(2)・getgid(2)・getegid(2)
            20 => Ok((self.files.process().0.into(), 0)),
            39 => Ok((PARENT.into(), 0)),
            23 => switching::become_number(Current(self.files.identity().user), Asked(low32(a))),
            181 => switching::become_number(Current(self.files.identity().group), Asked(low32(a))),
            // setgroups(2): 特権の無いプロセスは替えられない
            80 => Err(Stop::Errno(identity::NOT_PERMITTED)),
            82 => self.set_group(Asked(low32(a)), Group(low32(b))),
            24 | 25 => Ok((self.files.identity().user.into(), 0)),
            43 | 47 => Ok((self.files.identity().group.into(), 0)),
            33 => self.named(a, |files, path| files.may(path, mode(b) & 7)),
            37 => self.kill(int(a), int(b)),
            46 => self.sigaction(int(a), b, c),
            48 => self.sigprocmask(int(a), b, c),
            52 => self.sigpending(a),
            53 => self.sigaltstack(a, b),
            328 => self.signal_self(int(b)),
            41 => Ok(signed(self.files.duplicate(int(a), 0.., false)?.into())),
            42 => {
                let (read, write) = self.files.pipe()?;
                Ok((signed(read.into()).0, signed(write.into()).0))
            }
            // ioctl(2): どの記述子も端末ではない
            54 if b == SET_CLOSE_ON_EXEC || b == CLEAR_CLOSE_ON_EXEC => Ok(self.files.set_close_on_exec(int(a), b == SET_CLOSE_ON_EXEC).map(|()| DONE)?),
            54 => match (self.files.stat_open(int(a))?, b) {
                (Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. }, TERMINAL_ATTRIBUTES) => Err(Stop::Errno(NOT_TERMINAL)),
                (Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. }, _) => Err(Stop::Unmeasured(Case::Command)),
            },
            57 => self.pair(a, b, |files, to, path| files.make_link(to, Path::here(path))),
            58 => {
                let path = self.text(a)?;
                let to = self.files.link_target(Path::here(&path))?;
                // (長さは C の int で、負なら大きな長さとして断られる)
                let room = usize::try_from(int(c)).map_err(|_| Stop::from(Refusal::Invalid))?;
                let shown = to.get(..room).absent(Absent::PastEnd, &to).to_vec();
                self.give(b, &shown)
            }
            60 => Ok((self.files.umask(mode(a)).into(), 0)),
            65 => Ok(self.memory.sync(sake_geom::Span { start: a, len: b }, low32(c)).map(|()| DONE)?),
            73 => Ok(self.memory.unmap(sake_geom::Span { start: a, len: b }).map(|()| DONE)?),
            74 => Ok(self.memory.protect(sake_geom::Span { start: a, len: b }, low32(c)).map(|()| DONE)?),
            90 => Ok(self.files.duplicate_to(int(a), sake_files::Onto(int(b))).map(|()| signed(int(b).into()))?),
            92 => self.fcntl(int(a), int(b), c),
            // fsync(2): 内容は書いたときに置き場所へ渡してある
            95 => match self.files.stat_open(int(a))? {
                Shown::Node(_) => Ok(DONE),
                // (外の口はどれもパイプ)
                Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => Err(Refusal::Invalid.into()),
            },
            128 => self.pair(a, b, |files, from, to| files.rename(Path::here(from), Path::here(to), Replace::Over)),
            136 => self.named(a, |files, path| files.make_directory(path, mode(b))),
            137 => self.named(a, Files::remove_directory),
            153 if self.outside(int(a))? == Some(INPUT) => Err(Refusal::NotSeekable.into()),
            153 => self.read(int(a), b, c, Some(d.cast_signed())),
            154 => self.write(int(a), b, c, Some(d.cast_signed())),
            MAP => Ok((self.memory.map(self.files, Request { at: a, size: b, protection: low32(c), flags: low32(d), fd: int(e), offset: f })?, 0)),
            199 if self.outside(int(a))?.is_some() => Err(Refusal::NotSeekable.into()),
            199 => self.seek(int(a), b.cast_signed(), int(c)),
            200 => self.named(a, |files, path| files.resize(path, b.cast_signed())),
            201 => Ok(self.files.resize_open(int(a), b.cast_signed()).map(|()| DONE)?),
            138 => {
                let touch = self.wanted(b)?;
                self.named(a, |files, path| files.touch(path, true, touch))
            }
            139 => {
                let touch = self.wanted(b)?;
                Ok(self.files.touch_open(int(a), touch).map(|()| DONE)?)
            }
            338 => self.stat(a, b, true),
            339 => self.stat_open(int(a), b),
            340 => self.stat(a, b, false),
            344 => self.entries(int(a), b, c, d),
            _ => Err(Stop::End(End::Unsupported(Unsupported::Call(number.saturating_add(BSD))))),
        }
    }
}

/// ファイルに残す、壁時計の時刻 (APFS は細かい時刻を残す)。
///
/// # 契約
/// - 後: 1970 年 1 月 1 日 0 時 (UTC) からの時刻。それより前なら 0 @test(sake-mac::calls calls::stat_and_times_reach_the_guest) @test(apfs_keeps_the_full_wall_clock_precision)
pub(crate) const fn stamp(wall: WallClock) -> Time {
    let elapsed = wall.since_unix_epoch();
    Time { seconds: elapsed.as_secs().cast_signed(), nanos: elapsed.subsec_nanos() }
}

#[cfg(test)]
mod tests;
