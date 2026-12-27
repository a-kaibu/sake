//! x86-64 の macOS のシステムコール: RAX の上の 8 ビットが種類 (2 が BSD)、下の 24 ビットが番号、引数は RDI・RSI・RDX・R10・R8・R9。
//! 成功なら CF が 0 で答えは RAX と RDX、失敗なら CF が 1 で RAX が errno になる。

use kome::Instant;
use sake_core::host::{Clock, Console, WallClock, Written};
use sake_cpu::Flags;
use sake_cpu::alu::low32;
use sake_files::store::Store;
use sake_files::{Failure, Files, Path, Refusal, Kind, Replace, Shown, Time, Times, Touch, Whence};
use sake_guestmem::region::Region;
use sake_mac_core::objc;
use sake_mac_core::libsystem::PAGE;
use sake_mac_core::stdio::CLASS;
use sake_num::{Absent, OrAbsent as _};
use sake_process::abort::Abort;
use sake_process::input::{Arrival, Input, Span};
use sake_x64::{Cpu, Reg};

use crate::dynamic::{APPLICATION_KIT, FRAMEWORKS, LIBRARY, OBJC};
use crate::end::{Signal, Case, End, Unsupported, state};
use crate::flags;
use crate::mman::{self, ProcessMemory, Request, room};
use crate::stat;
use crate::transfer::{self, Sink, Unwritable};

/// BSD のシステムコールの種類。
const BSD: u32 = 2 << 24;
/// RAX の中の番号。
const NUMBER: u32 = 0xFF_FFFF;
/// 引数で番号を渡すシステムコール (syscall)。
const INDIRECT: u32 = 0;
/// kill(2) と SIGABRT の番号。
const KILL: u32 = 37;
const ABORT: i32 = 6;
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

mod messaging;
mod poll;
mod socket;
mod stdio;
mod xmm;
pub use stdio::Libc;
pub(crate) use messaging::Messaging;
/// 画面の操作を断った理由。
pub use sake_mac_core::appkit::views::Refused;

/// 失敗の errno。
///
/// # 契約
/// - 後: macOS の番号 @test(every_call_answers_as_macos_did)
#[must_use]
#[flux_rs::spec(fn(Refusal) -> u8{v: 0 < v && v < 107})]
const fn errno(refusal: Refusal) -> u8 {
    match refusal {
        Refusal::NotPermitted => 1,
        Refusal::NoEntry => 2,
        Refusal::TimedOut => 60,
        Refusal::HostUnreachable => 65,
        Refusal::Io => 5,
        Refusal::Running => 26,
        Refusal::NoDevice => 19,
        Refusal::FileTooLarge => 27,
        Refusal::NothingThere => 6,
        Refusal::BadDescriptor => 9,
        Refusal::Denied => 13,
        Refusal::Busy => 16,
        Refusal::Exists => 17,
        Refusal::NotDirectory => 20,
        Refusal::IsDirectory => 21,
        Refusal::Invalid => 22,
        Refusal::TooManyOpen => 24,
        Refusal::NoSpace => 28,
        Refusal::NotSeekable => 29,
        Refusal::NoReader => 32,
        Refusal::MessageTooLong => 40,
        Refusal::NotConnected => 57,
        Refusal::NotSocket => 38,
        Refusal::ConnectionRefused => 61,
        Refusal::AlreadyConnected => 56,
        Refusal::AddressInUse => 48,
        Refusal::AddressNotAvailable => 49,
        Refusal::NetworkUnreachable => 51,
        Refusal::InProgress => 36,
        Refusal::AlreadyInProgress => 37,
        Refusal::ConnectionAborted => 53,
        Refusal::NoDestination => 39,
        Refusal::WrongType => 41,
        Refusal::ConnectionReset => 54,
        Refusal::WouldBlock => 35,
        Refusal::TooManyLinks => 62,
        Refusal::TooLong => 63,
        Refusal::NotEmpty => 66,
        Refusal::NotSupported => 45,
        // (macOS の、無い属性は ENOATTR)
        Refusal::NoData => 93,
        Refusal::Overflow => 84,
    }
}

/// システムコールを処理した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 答えを書いて続ける。
    Continue,
    /// プロセスが終わる。値は終了コード。
    Exit(u8),
    /// プロセスが自分へ SIGABRT を送った。
    Abort,
    /// 標準入力に何も届いていない。何も変えていないので、届いてから同じ呼び出しを行う。
    Wait,
}

/// 答えにならない終わり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// 標準入力か外との通信を待つ。
    Wait,
    /// errno を返す。
    Errno(u8),
    /// 確かめていない使い方。
    Unmeasured(Case),
    /// 実行を止める。
    End(End),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Stop {
        match failure {
            Failure::Refused(refusal) => refusal.into(),
            Failure::Unmeasured(case) => Stop::Unmeasured(Case::Files(case)),
            // (`/proc` は Linux だけにある)
            Failure::Unnamed(_) => Stop::Unmeasured(Case::Files(sake_files::Case::Processes)),
            Failure::Broken(what) => Stop::End(state(what)),
        }
    }
}

impl From<mman::Failure> for Stop {
    fn from(failure: mman::Failure) -> Stop {
        match failure {
            mman::Failure::Refused(refusal) => refusal.into(),
            mman::Failure::NoMemory => Stop::Errno(NO_MEMORY),
            mman::Failure::Unmeasured(case) => Stop::Unmeasured(case),
            mman::Failure::End(end) => Stop::End(end),
        }
    }
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Stop {
        Stop::Errno(errno(refusal))
    }
}

impl From<Unwritable> for Stop {
    fn from(unwritable: Unwritable) -> Stop {
        match unwritable {
            Unwritable::BadDescriptor => Refusal::BadDescriptor.into(),
            Unwritable::BadAddress => Stop::Errno(BAD_ADDRESS),
            Unwritable::Unmeasured => Stop::Unmeasured(Case::Address),
        }
    }
}

impl From<Abort> for Stop {
    fn from(abort: Abort) -> Stop {
        Stop::End(End::from(abort))
    }
}

impl From<End> for Stop {
    fn from(end: End) -> Stop {
        Stop::End(end)
    }
}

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

/// 標準入力と標準出力のパイプの時刻。標準入力の書く側は別のプロセスなので、書いた時刻は、届いたのを初めて見た時とする。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StandardPipe {
    /// 最後に読もうとした時刻。
    read: Time,
    /// 最後に届いた時刻。
    written: Time,
    /// 届いたものを全て読んだ。
    drained: bool,
    /// 標準出力と標準エラー出力のパイプを作った時刻。
    made: Time,
    /// 最後にそこへ書いた時刻。
    sent: Time,
}

impl StandardPipe {
    /// `now` に、届いて待っているものを見た。
    fn seen(&mut self, now: Time) {
        if self.written == Time::default() {
            (self.read, self.written) = (now, now);
        } else if self.drained {
            self.written = now;
        }
        self.drained = false;
    }

    /// 読む側の時刻 (XNU の `pipe_stat`)。何も届いていなければ、作った時刻の代わりに `now`。
    fn times(&mut self, now: Time) -> Times {
        if self.written == Time::default() {
            (self.read, self.written) = (now, now);
            self.drained = true;
        }
        Times { accessed: self.read, modified: self.written, changed: self.written, born: Time::default() }
    }

    /// `now` に、書く側へ書いた。
    fn send(&mut self, now: Time) {
        self.sent_times(now);
        self.sent = now;
    }

    /// 書く側の時刻 (ファイルの層のパイプと同じく、読んだ時刻は作った時刻)。まだ作った時刻が無ければ `now`。
    fn sent_times(&mut self, now: Time) -> Times {
        if self.made == Time::default() {
            (self.made, self.sent) = (now, now);
        }
        Times { accessed: self.made, modified: self.sent, changed: self.sent, born: Time::default() }
    }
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
        if number == 1 {
            let [code, ..] = arguments[0].to_le_bytes();
            return Ok(Outcome::Exit(code));
        }
        if number == KILL {
            let [pid, signal, ..] = arguments;
            // (確かめたのは、自分へ SIGABRT を送る形だけ)
            if int(pid) == self.files.process().0.cast_signed() && int(signal) == ABORT {
                return Ok(Outcome::Abort);
            }
            return Err(End::Unsupported(Unsupported::Use(number, Case::Signal)));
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
            6 => Ok(self.files.close(int(a)).map(|()| DONE)?),
            9 => self.pair(a, b, |files, from, to| files.link(Path::here(from), true, Path::here(to))),
            10 => self.named(a, Files::unlink),
            12 => self.named(a, Files::enter),
            13 => Ok(self.files.enter_open(int(a)).map(|()| DONE)?),
            15 => self.named(a, |files, path| files.set_mode(path, mode(b))),
            // getpid(2)・getppid(2)・getuid(2)・geteuid(2)・getgid(2)・getegid(2)
            20 => Ok((self.files.process().0.into(), 0)),
            39 => Ok((PARENT.into(), 0)),
            24 | 25 => Ok((self.files.identity().user.into(), 0)),
            43 | 47 => Ok((self.files.identity().group.into(), 0)),
            33 => self.named(a, |files, path| files.may(path, mode(b) & 7)),
            41 => Ok(signed(self.files.duplicate(int(a), 0.., false)?.into())),
            42 => {
                let (read, write) = self.files.pipe()?;
                Ok((signed(read.into()).0, signed(write.into()).0))
            }
            // ioctl(2): どの記述子も端末ではない
            54 => match (self.files.stat_open(int(a))?, b) {
                (Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous, TERMINAL_ATTRIBUTES) => Err(Stop::Errno(NOT_TERMINAL)),
                (Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous, _) => Err(Stop::Unmeasured(Case::Command)),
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
                Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous => Err(Refusal::Invalid.into()),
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

    /// ゲストの `at` から、0 で終わる名前を読む。終わりの 0 は含めない。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<Vec<u8>, Stop>)]
    fn text(&mut self, at: u64) -> Result<Vec<u8>, Stop> {
        let mut text = Vec::new();
        for step in 0..PATH_MAX {
            let mut byte = [0];
            if self.memory.copy_in(self.files, at.wrapping_add(step), &mut byte)? == 0 {
                return Err(Stop::Unmeasured(Case::Address));
            }
            if byte == [0] {
                return Ok(text);
            }
            text.extend_from_slice(&byte);
        }
        Err(Stop::Unmeasured(Case::Files(sake_files::Case::LongName)))
    }

    /// 名前を一つ取る操作。
    #[flux_rs::spec(fn<F>(&mut Self, u64, F) -> Result<(u64, u64), Stop>)]
    fn named<F: FnOnce(&mut Files<S>, Path<'_>) -> Result<(), Failure>>(&mut self, at: u64, act: F) -> Answer {
        let path = self.text(at)?;
        act(self.files, Path::here(&path))?;
        Ok(DONE)
    }

    /// 名前を二つ取る操作。
    #[flux_rs::spec(fn<F>(&mut Self, u64, u64, F) -> Result<(u64, u64), Stop>)]
    fn pair<F: FnOnce(&mut Files<S>, &[u8], &[u8]) -> Result<(), Failure>>(&mut self, first: u64, second: u64, act: F) -> Answer {
        let (first, second) = (self.text(first)?, self.text(second)?);
        act(self.files, &first, &second)?;
        Ok(DONE)
    }

    /// getdirentries64(2): 名前を struct dirent の並びにして `at` へ、読み始めた位置を `position` へ書く。
    #[flux_rs::spec(fn(&mut Self, i32, u64, u64, u64) -> Result<(u64, u64), Stop>)]
    fn entries(&mut self, fd: i32, at: u64, size: u64, position: u64) -> Answer {
        let room = usize::try_from(size).map_err(|_| Stop::Unmeasured(Case::Address))?;
        let listed = self.files.read_directory(fd, room)?;
        let mut data = Vec::new();
        for entry in &listed.entries {
            let kind: u8 = match entry.kind {
                Kind::Directory => 4,
                Kind::File => 8,
                Kind::Link => 10,
        Kind::Device(_) => 2,
        Kind::Fifo => 1,
        Kind::Socket => 12,
            };
            let start = data.len();
            data.extend_from_slice(&entry.number.to_le_bytes());
            // (d_seekoff は APFS では 0)
            data.extend_from_slice(&[0; 8]);
            data.extend_from_slice(&u16::try_from(entry.length).map_err(|_| Stop::Unmeasured(Case::Address))?.to_le_bytes());
            data.extend_from_slice(&u16::try_from(entry.name.len()).map_err(|_| Stop::Unmeasured(Case::Address))?.to_le_bytes());
            data.push(kind);
            data.extend_from_slice(&entry.name);
            data.resize(start.saturating_add(entry.length), 0);
        }
        let answer = self.give(at, &data)?;
        self.give(position, &listed.position.to_le_bytes())?;
        if let Some(end) = listed.end {
            self.give(at.wrapping_add(size).wrapping_sub(4), &u32::from(end).to_le_bytes())?;
        }
        Ok(answer)
    }

    /// stat64(2) と lstat64(2): `name` の指すものを `at` へ書く。
    #[flux_rs::spec(fn(&mut Self, u64, u64, bool) -> Result<(u64, u64), Stop>)]
    fn stat(&mut self, name: u64, at: u64, follow: bool) -> Answer {
        let path = self.text(name)?;
        let stat = self.files.stat(Path::here(&path), follow)?;
        self.put(at, stat::node(stat))
    }

    /// fstat64(2)。
    #[flux_rs::spec(fn(&mut Self, i32, u64) -> Result<(u64, u64), Stop>)]
    fn stat_open(&mut self, fd: i32, at: u64) -> Answer {
        match self.outside(fd)? {
            Some(INPUT) => return self.stat_input(at),
            Some(_) => return self.stat_output(at),
            None => {}
        }
        // (時刻を先に見る: 残していない読んだ時刻が、ここで残る)
        let times = self.files.times_open(fd)?;
        let shown = self.files.stat_open(fd)?;
        let identity = self.files.identity();
        let data = match shown {
            Shown::Node(seen) => stat::node(seen),
            Shown::Pipe { .. } | Shown::Outside(_) => stat::pipe(shown, times, (identity.user, identity.group)),
            // (macOS の側は、ソケットを作らない)
            Shown::Socket { .. } | Shown::Anonymous => return Err(Stop::Unmeasured(Case::Command)),
        };
        self.put(at, data)
    }

    /// 標準入力の `fstat64`: パイプの読む側。大きさは、今届いて待っている長さ。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(u64, u64), Stop>)]
    fn stat_input(&mut self, at: u64) -> Answer {
        let now = stamp(self.host.wall());
        let waiting = if self.input.wait(Some(Span::from_nanos(0))).map_err(End::Host)? == Arrival::Bytes {
            self.pipe.seen(now);
            self.input.arrived().map_err(End::Host)?.len()
        } else {
            0
        };
        let identity = self.files.identity();
        let data = stat::input(sake_mem::guest::len64(waiting), self.pipe.times(now), (identity.user, identity.group));
        // (入れ物より多くが届いているときの大きさは、確かめていない)
        let data = data.ok_or(Stop::Unmeasured(Case::Files(sake_files::Case::Outside)))?;
        self.put(at, Some(data))
    }

    /// 標準出力と標準エラー出力の `fstat64`: パイプの書く側。書いたものはすぐに受け取られるので、大きさは 0。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(u64, u64), Stop>)]
    fn stat_output(&mut self, at: u64) -> Answer {
        let times = self.pipe.sent_times(stamp(self.host.wall()));
        let identity = self.files.identity();
        self.put(at, stat::output(times, (identity.user, identity.group)))
    }

    /// `struct stat` を `at` へ書く。
    #[flux_rs::spec(fn(&mut Self, u64, Option<Vec<u8>>) -> Result<(u64, u64), Stop>)]
    fn put(&mut self, at: u64, data: Option<Vec<u8>>) -> Answer {
        let data = data.ok_or(Stop::End(state("struct stat に入らない数がある")))?;
        if self.memory.copy_out(self.files, at, &data)? < data.len() {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        Ok(DONE)
    }

    /// `utimes` の頼む時刻。番地が 0 なら、二つとも今。
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<Touch, Stop>)]
    fn wanted(&mut self, at: u64) -> Result<Touch, Stop> {
        if at == 0 {
            return Ok(Touch::NOW);
        }
        let mut timevals = [[0; 16]; 2];
        for (timeval, step) in timevals.iter_mut().zip([0, 16]) {
            if self.memory.copy_in(self.files, at.wrapping_add(step), timeval)? < timeval.len() {
                return Err(Stop::Errno(BAD_ADDRESS));
            }
        }
        Ok(stat::touch(timevals))
    }

    /// `data` をゲストの `at` へ書き、長さを答える。
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<(u64, u64), Stop>)]
    fn give(&mut self, at: u64, data: &[u8]) -> Answer {
        if self.memory.copy_out(self.files, at, data)? < data.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok((sake_mem::guest::len64(data.len()), 0))
    }

    /// ゲストの `at` から `size` バイト。触れられない番地に当たれば、その前まで。
    #[flux_rs::spec(fn(&mut Self, u64, usize) -> Result<Vec<u8>, Stop>)]
    fn take(&mut self, at: u64, size: usize) -> Result<Vec<u8>, Stop> {
        let mut data = Vec::new();
        while data.len() < size {
            let done = data.len();
            room(&mut data, size.min(done.saturating_add(PIECE)))?;
            let piece = data.get_mut(done..).absent_default(Absent::PastEnd);
            let asked = piece.len();
            let copied = self.memory.copy_in(self.files, at.wrapping_add(sake_mem::guest::len64(done)), piece)?;
            if copied < asked {
                data.truncate(done.saturating_add(copied));
                break;
            }
        }
        Ok(data)
    }

    /// 記述子が指す外の口。
    fn outside(&self, fd: i32) -> Result<Option<u32>, Stop> {
        Ok(match self.files.stat_open(fd)? {
            Shown::Outside(outside) => Some(outside),
            Shown::Node(_) | Shown::Pipe { .. } | Shown::Socket { .. } | Shown::Anonymous => None,
        })
    }

    /// 読む (`read`・`pread`)。
    #[flux_rs::spec(fn(&mut Self, i32, u64, u64, Option<i64>) -> Result<(u64, u64), Stop>)]
    fn read(&mut self, fd: i32, at: u64, count: u64, offset: Option<i64>) -> Answer {
        length(count)?;
        // (外の口で読めるのは標準入力だけ)
        if offset.is_none() && self.outside(fd)?.is_some() && self.files.opened(fd)?.access.reads() {
            return self.read_input(at, length(count)?);
        }
        // (ソケットの読みは、旗の無い recv)
        if offset.is_none() && self.files.socket_facts(fd).is_ok() {
            return self.receive(fd, (at, count), 0, (0, 0));
        }
        // 今読める長さ (一バイトは残し、空なら空としての答えを層から受け取る) までだけ用意する。
        let ready = match self.files.stat_open(fd)? {
            Shown::Node(stat) => stat.size,
            Shown::Pipe { waiting, .. } => sake_mem::guest::len64(waiting),
            Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous => 0,
        };
        let mut out = Vec::new();
        room(&mut out, length(count.min(ready.max(1)))?)?;
        let got = match offset {
            None => self.files.read(fd, &mut out)?,
            Some(offset) => self.files.read_at(fd, &mut out, offset)?,
        };
        out.truncate(got);
        if offset.is_none() {
            return self.give(at, &out);
        }
        if self.memory.copy_out(self.files, at, &out)? < got { Err(Stop::Errno(BAD_ADDRESS)) } else { Ok((sake_mem::guest::len64(got), 0)) }
    }

    /// 標準入力を読む。パイプと同じく、届いている分だけを渡し、何も届いていなければ届くか終わるまで待つ。
    #[flux_rs::spec(fn(&mut Self, u64, usize) -> Result<(u64, u64), Stop>)]
    fn read_input(&mut self, at: u64, count: usize) -> Answer {
        let now = stamp(self.host.wall());
        if count == 0 {
            // (何も頼まなくても、読もうとした時刻は残る)
            self.pipe.times(now);
            self.pipe.read = now;
            return Ok(DONE);
        }
        let data = self.arrived(count)?;
        // (全てを写せなければ、何も読んでいない。写せた所までは書いてある)
        if self.memory.copy_out(self.files, at, &data)? < data.len() {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        self.drain(data.len())?;
        Ok((sake_mem::guest::len64(data.len()), 0))
    }

    /// 標準入力に届いている分の先頭 `count` バイトまで (取り去らない)。何も届いていなければ待つ。終わっていれば空。
    fn arrived(&mut self, count: usize) -> Result<Vec<u8>, Stop> {
        let now = stamp(self.host.wall());
        self.pipe.times(now);
        self.pipe.read = now;
        if self.input.wait(Some(Span::from_nanos(0))).map_err(End::Host)? == Arrival::Nothing {
            return Err(Stop::Wait);
        }
        let arrived = self.input.arrived().map_err(End::Host)?;
        if !arrived.is_empty() {
            self.pipe.seen(now);
        }
        Ok(arrived.get(..count).absent(Absent::PastEnd, arrived).to_vec())
    }

    /// 届いている分の先頭から `done` バイトを取り去る。
    fn drain(&mut self, done: usize) -> Result<(), Stop> {
        let whole = done == self.input.arrived().map_err(End::Host)?.len();
        self.pipe.drained = whole;
        self.input.consume(done);
        Ok(())
    }

    /// 書く (`write`・`pwrite`)。
    #[flux_rs::spec(fn(&mut Self, i32, u64, u64, Option<i64>) -> Result<(u64, u64), Stop>)]
    fn write(&mut self, fd: i32, at: u64, count: u64, offset: Option<i64>) -> Answer {
        let size = length(count)?;
        // (pwrite の位置 -1 は、記述子を見る前に断る)
        if offset == Some(-1) {
            return Err(Refusal::Invalid.into());
        }
        // (ソケットの書きは、旗の無い send)
        if offset.is_none() && self.files.socket_facts(fd).is_ok() {
            return self.send(fd, (at, count), 0, (0, 0));
        }
        let outside = if offset.is_none() { self.outside(fd)? } else { None };
        let writes = self.files.opened(fd)?.access.writes();
        // (書けない記述子は、番地より先に断る)
        let data = if writes { self.take(at, size)? } else { Vec::new() };
        let cut = writes && data.len() < size;
        match transfer::sink(outside, offset, writes, cut)? {
            Sink::Host(stream) => {
                self.pipe.send(stamp(self.host.wall()));
                if self.host.write(stream, &data).map_err(End::Host)? == Written::Unread {
                    return Err(Stop::End(End::Signaled(Signal::Pipe)));
                }
            }
            Sink::Here => self.files.write(fd, &data)?,
            Sink::At(offset) => self.files.write_at(fd, &data, offset)?,
        }
        if cut {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        Ok((count, 0))
    }

    /// 位置を動かす (`lseek`)。
    #[flux_rs::spec(fn(&mut Self, i32, i64, i32) -> Result<(u64, u64), Stop>)]
    fn seek(&mut self, fd: i32, offset: i64, whence: i32) -> Answer {
        let Some(whence) = transfer::whence(whence) else {
            // (位置 0 だけ進めるのは、位置を変えない)
            self.files.seek(fd, 0, Whence::Current)?;
            return Err(Refusal::Invalid.into());
        };
        Ok(signed(self.files.seek(fd, offset, whence)?))
    }

    /// 記述子の操作 (`fcntl`)。
    #[flux_rs::spec(fn(&mut Self, i32, i32, u64) -> Result<(u64, u64), Stop>)]
    fn fcntl(&mut self, fd: i32, command: i32, value: u64) -> Answer {
        match command {
            0 | 67 => Ok(signed(self.files.duplicate(fd, int(value).., command == 67)?.into())),
            1 => Ok((self.files.closes_on_exec(fd)?.into(), 0)),
            2 => Ok(self.files.set_close_on_exec(fd, value & 1 != 0).map(|()| DONE)?),
            3 => Ok((flags::shown(self.files.opened(fd)?).into(), 0)),
            4 => Ok(self.files.set_status(fd, flags::set(value)).map(|()| DONE)?),
            _ => match self.files.stat_open(fd)? {
                Shown::Node(_) if command > COMMANDS => Err(Stop::Errno(NOT_TERMINAL)),
                Shown::Pipe { .. } if command > COMMANDS => Err(Refusal::BadDescriptor.into()),
                Shown::Node(_) | Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous => Err(Stop::Unmeasured(Case::Command)),
            },
        }
    }
}

/// 一度に読み書きする長さ。
///
/// # 契約
/// - 拒む: 上限を超えれば EINVAL @test(a_transfer_takes_only_what_is_there)
/// - 後: `count`
fn length(count: u64) -> Result<usize, Stop> {
    match usize::try_from(count) {
        Ok(size) if count <= TRANSFER_MAX => Ok(size),
        Ok(_) | Err(_) => Err(Refusal::Invalid.into()),
    }
}

/// ファイルに残す、壁時計の時刻 (APFS は細かい時刻を残す)。
///
/// # 契約
/// - 後: 1970 年 1 月 1 日 0 時 (UTC) からの時刻。それより前なら 0 @test(sake-mac::calls calls::stat_and_times_reach_the_guest)
pub(crate) const fn stamp(wall: WallClock) -> Time {
    let ticks = wall.utc.saturating_sub(WallClock::EPOCH_1970);
    Time { seconds: (ticks / 10_000_000).cast_signed(), nanos: low32((ticks % 10_000_000).wrapping_mul(100)) }
}
