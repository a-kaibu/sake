//! Linux のシステムコールの意味。番号と引数をどのレジスタで受け、答えをどこへ戻すかは [`crate::machine`]、番号の表は
//! [`numbers`] が持つ。番地と長さは 64 ビットで受け、構造体の中の `long` の幅は [`Abi`] で決まる。

use std::ffi::CStr;

use sake::guest::{host_len, len64};
use sake::host::{Clock, Console, Control, Stream};
use sake_cpu::alu::low32;
use sake_guestmem::region::Region;
use sake_process::space::page_down;

use crate::abi::Abi;
use crate::end::{Case, End, Signal, Unsupported};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Direction, Failure, ProcessMemory};
use crate::signals::Signals;
use crate::thread::Thread;

pub mod numbers;
mod poll;
mod runtime;
mod signal;
mod time;

use self::time::Shape;

/// 名乗るカーネルの版 (uname の release)。システムコールの表の大きさ [`LAST_CALL`] もこの版のもの。
pub const RELEASE: &CStr = c"6.8.0";
/// [`RELEASE`] の最後のシステムコールの番号 (i386 と Arm64 で同じ)。これより大きい番号は ENOSYS。
const LAST_CALL: u32 = 461;
/// 一度に読み書きできる長さの上限 (MAX_RW_COUNT)。
const TRANSFER_LIMIT: u32 = 0x7FFF_F000;
/// readv・writev の並びの数の上限 (UIO_MAXIOV)。
const VECTOR_LIMIT: u32 = 1024;
/// パイプが一度に写す長さ。途中で触れられない番地に当たると、写し終えたこの長さの倍数だけが転送される。
const PIPE_PIECE: usize = 4096;
/// uname の欄の長さ (終わりの 0 を含む)。
const UTS_FIELD: usize = 65;

/// 実装しているシステムコール。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// exit、exit_group (スレッドは一つ)。
    Exit,
    /// read。
    Read,
    /// readv。
    ReadVector,
    /// write。
    Write,
    /// writev。
    WriteVector,
    /// brk。
    Break,
    /// mmap2 (位置はページで数える)。
    Map,
    /// mmap (位置はバイトで数える)。
    MapBytes,
    /// munmap。
    Unmap,
    /// mprotect。
    Protect,
    /// uname。
    Name,
    /// getpid、gettid (最初のスレッドの番号はプロセスの番号)。
    Process,
    /// getppid。
    Parent,
    /// getuid・geteuid (16 ビット)。
    User16,
    /// getgid・getegid (16 ビット)。
    Group16,
    /// getuid32・geteuid32。
    User,
    /// getgid32・getegid32。
    Group,
    /// set_tid_address。
    ThreadAddress,
    /// set_robust_list。
    RobustList,
    /// ioctl。
    Control,
    /// poll。
    Poll,
    /// ppoll。
    PollFor,
    /// rt_sigaction。
    SignalAction,
    /// rt_sigprocmask。
    SignalMask,
    /// sigaltstack。
    SignalStack,
    /// setuid (16 ビット)。
    SetUser16,
    /// setgid (16 ビット)。
    SetGroup16,
    /// setuid32。
    SetUser,
    /// setgid32。
    SetGroup,
    /// getrandom。
    Random,
    /// i386 の getrlimit (値の上限が符号つきの 32 ビットの、古いもの)。
    OldLimit,
    /// getrlimit (i386 では ugetrlimit)。
    Limit,
    /// prlimit64。
    Limits,
    /// prctl。
    ProcessControl,
    /// rseq。
    Restartable,
    /// sendfile。
    SendFile,
    /// sendfile64。
    SendFile64,
    /// time。
    Seconds,
    /// gettimeofday。
    TimeOfDay,
    /// clock_gettime (時刻の欄は `long`)。
    Clock,
    /// i386 の clock_gettime64。
    Clock64,
}

/// 命令がカーネルに求めること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 番号。
    pub number: u32,
    /// 引数。32 ビットのプロセスでは、上の半分は 0。
    pub arguments: [u64; 6],
    /// 呼んだスレッドのスタックポインタ。
    pub pointer: u64,
}

/// システムコールを処理した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 答えをレジスタへ戻して続ける。失敗なら errno の負の数。
    Answer(u64),
    /// プロセスが終わる。値は終了コード。
    Exit(u8),
    /// 捕まえられないシグナルで終わる。
    Killed(Signal),
}

/// レジスタへ戻す答え。
///
/// # 契約
/// - 後: 成功なら値、失敗なら errno の負の数 @test(sake-linux calls::tests::errors_come_back_as_negative_numbers)
///
/// 篩型で絞らない: 答えはどの値でも (そのまま渡すだけ)
#[flux_rs::spec(fn(Result<u64, Errno>) -> u64)]
fn answer(result: Result<u64, Errno>) -> u64 {
    match result {
        Ok(value) => value,
        Err(error) => u64::from(error.number()).wrapping_neg(),
    }
}

/// 16 ビットの識別。収まらない値は 65534 (overflowuid) になる。
///
/// # 契約
/// - 後: 16 ビットに収まれば同じ値、収まらなければ 65534 @test(sake-linux calls::tests::wide_identities_overflow_in_the_old_calls)
#[flux_rs::spec(fn(u32) -> u32{v: v <= 65535})]
const fn narrow(id: u32) -> u32 {
    if id <= 0xFFFF { id } else { 65534 }
}

/// 16 ビットの識別の引数。上の半分は見ない。
///
/// # 契約
/// - 後: 下の 16 ビット。それが -1 なら 32 ビットの -1 @test(sake-linux calls::tests::wide_identities_overflow_in_the_old_calls)
///
/// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
#[flux_rs::spec(fn(u32) -> u32)]
const fn widen(id: u32) -> u32 {
    let low = id & 0xFFFF;
    if low == 0xFFFF { u32::MAX } else { low }
}

/// 標準の入出力の記述子の向き。
///
/// # 契約
/// - 拒む: 開いていない記述子なら `None`
/// - 後: 0 は読む端、1 と 2 は書く端
///
/// 篩型で絞らない: 記述子はどの値でも (ゲストが決める)
#[flux_rs::spec(fn(u32) -> Option<Direction>)]
const fn direction(descriptor: u32) -> Option<Direction> {
    match descriptor {
        0 => Some(Direction::Read),
        1 | 2 => Some(Direction::Write),
        _ => None,
    }
}

/// 書ける記述子の流れ。
///
/// # 契約
/// - 拒む: 書けない記述子なら EBADF
/// - 後: 1 は標準出力、2 は標準エラー
///
/// 篩型で絞らない: 記述子はどの値でも (ゲストが決める)
#[flux_rs::spec(fn(u32) -> Result<Stream, Errno>)]
const fn output(descriptor: u32) -> Result<Stream, Errno> {
    match descriptor {
        1 => Ok(Stream::Out),
        2 => Ok(Stream::Err),
        _ => Err(Errno::BadDescriptor),
    }
}

/// パイプへの ioctl の答え。
///
/// # 契約
/// - 拒む: 開いていない記述子なら EBADF、端末への命令なら ENOTTY。届いている長さ・待たない読み書き・知らせと、他の命令は扱わない使い方
/// - 後: exec で閉じる印の付け外しは 0 (exec は無い) @test(startup_calls_match_linux)
///
/// 篩型で絞らない: 記述子と命令はどの値でも (ゲストが決める)
#[flux_rs::spec(fn(u32, u32) -> Result<u64, Failure>)]
const fn control(descriptor: u32, command: u32) -> Result<u64, Failure> {
    if direction(descriptor).is_none() {
        return Err(Failure::Errno(Errno::BadDescriptor));
    }
    match command {
        // FIONREAD、FIONBIO、FIOASYNC。
        0x541B | 0x5421 | 0x5452 => Err(Failure::Unsupported(Case::PipeControl)),
        // FIONCLEX、FIOCLEX。
        0x5450 | 0x5451 => Ok(0),
        // 端末の命令の組 (TCGETS から)。
        0x5401..=0x545F => Err(Failure::Errno(Errno::NotTerminal)),
        _ => Err(Failure::Unsupported(Case::PipeControl)),
    }
}

/// 読み書きするゲストの範囲 (先頭と長さ)。
type Piece = (u64, u64);

/// 一度に読み書きする長さ。
///
/// # 契約
/// - 後: `len` と、一度に読み書きできる上限の、小さい方 @test(sake-linux calls::tests::transfers_are_cut_at_the_limit)
///
/// 篩型で絞らない: 長さはどの値でも (ゲストが決める)
#[flux_rs::spec(fn(u64) -> usize)]
fn transfer(len: u64) -> usize {
    host_len(low32(len.min(u64::from(TRANSFER_LIMIT))))
}

/// システムコールが使うもの。
pub(crate) struct Service<'a, R, H, I> {
    /// 実行ファイルの種類。
    pub abi: Abi,
    /// ゲストのメモリ。
    pub memory: &'a mut ProcessMemory<R>,
    /// ホスト。
    pub host: &'a mut H,
    /// 標準入力。
    pub input: &'a mut I,
    /// スレッドが自分について持つもの。
    pub thread: &'a mut Thread,
    /// シグナルの設定。
    pub signals: &'a mut Signals,
}

impl<R: Region, H: Clock + Console + Control, I: Input> Service<'_, R, H, I> {
    /// `request` のシステムコールを処理する。
    ///
    /// # 契約
    /// - 拒む: 実装していない番号と扱わない使い方は `Unsupported`、ホストか kome の失敗なら `End`
    /// - 後: 終わるシステムコールなら終了コード、他はレジスタへ戻す答え @test(sort_orders_like_linux)
    /// - 変える: self.host, self.input, self.memory, self.signals, self.thread
    /// - 失敗: 変えうる self.host, self.input, self.memory, self.signals, self.thread — 処理の途中で止まる @test(sake-linux::run unknown_calls_stop_with_their_number)
    pub fn call(&mut self, request: &Request) -> Result<Outcome, End> {
        let number = request.number;
        let Some(call) = numbers::numbered(self.abi, number) else {
            return if number > LAST_CALL { Ok(Outcome::Answer(answer(Err(Errno::NoCall)))) } else { Err(End::Unsupported(Unsupported::Call(number))) };
        };
        settle(number, self.perform(call, request))
    }

    /// システムコール `call` を行う。
    ///
    /// # 契約
    /// - 拒む: Linux が断れば errno、扱わない使い方なら `Unsupported`、ホストか kome の失敗なら `End`
    /// - 後: 終わるシステムコールなら終了コード、他は成功の答え @test(sort_orders_like_linux)
    /// - 変える: self.host, self.input, self.memory, self.signals, self.thread
    /// - 失敗: 変えうる self.host, self.input, self.memory, self.signals, self.thread — 処理の途中で止まる
    fn perform(&mut self, call: Call, request: &Request) -> Result<Outcome, Failure> {
        // 番地・長さ・位置は 64 ビットのまま、C の int・unsigned int の引数は下の 32 ビットだけを見る。
        let [first, second, third, fourth, fifth, sixth] = request.arguments;
        let [first32, second32, third32, fourth32, fifth32, _] = request.arguments.map(low32);
        match call {
            Call::Exit => {
                let [code, ..] = first32.to_le_bytes();
                return Ok(Outcome::Exit(code));
            }
            Call::Read => self.read(first32, &[(second, third)]),
            Call::ReadVector => self.pieces(direction(first32).is_some(), second, third).and_then(|pieces| self.read(first32, &pieces)),
            Call::Write => self.write(first32, &[(second, third)]),
            Call::WriteVector => self.pieces(direction(first32).is_some(), second, third).and_then(|pieces| self.write(first32, &pieces)),
            Call::Break => self.memory.set_break(first).map_err(Failure::End),
            Call::Map => self.memory.map(first, second, third32, fourth32, direction(fifth32)),
            Call::MapBytes => if page_down(sixth) == sixth { self.memory.map(first, second, third32, fourth32, direction(fifth32)) } else { Err(Errno::Invalid.into()) },
            Call::Unmap => self.memory.unmap(first, second),
            Call::Protect => self.memory.protect(first, second, third),
            Call::Name => self.name(first),
            // set_tid_address の答えもスレッドの番号。覚えた番地に 0 を書くのは、同じメモリを使う他のスレッドが残っているときだけ (スレッドは一つ)。
            Call::Process | Call::ThreadAddress => Ok(self.thread.identity().process.into()),
            Call::Parent => Ok(self.thread.identity().parent.into()),
            Call::User16 => Ok(narrow(self.thread.identity().user).into()),
            Call::Group16 => Ok(narrow(self.thread.identity().group).into()),
            Call::User => Ok(self.thread.identity().user.into()),
            Call::Group => Ok(self.thread.identity().group.into()),
            // 並び (三つの long の頭) は、プロセスの外と分け合うメモリの鍵を、持ち主が終わったと印すために読まれる (分け合うメモリは無い)。
            Call::RobustList => if second == len64(self.abi.word()).saturating_mul(3) { Ok(0) } else { Err(Errno::Invalid.into()) },
            Call::Control => control(first32, second32),
            Call::Poll => self.poll(first, second32, third32),
            Call::PollFor => self.poll_for(first, second32, third, fourth, fifth),
            Call::SignalAction => self.signal_action(first32, second, third, fourth),
            Call::SignalMask => self.signal_mask(first32, second, third, fourth),
            Call::SignalStack => self.signal_stack(request.pointer, first, second),
            Call::SetUser16 => self.thread.set_user(widen(first32)).map_err(Failure::from),
            Call::SetGroup16 => self.thread.set_group(widen(first32)).map_err(Failure::from),
            Call::SetUser => self.thread.set_user(first32).map_err(Failure::from),
            Call::SetGroup => self.thread.set_group(first32).map_err(Failure::from),
            Call::Random => self.random(first, second, third32),
            Call::OldLimit => self.limit(first32, second, i32::MAX.cast_unsigned().into()),
            Call::Limit => self.limit(first32, second, self.abi.width().last().get()),
            Call::Limits => self.limits(first32, second32, third, fourth),
            Call::ProcessControl => self.process_control(first32, second),
            Call::Restartable => return self.restartable(first, second32, third32, fourth32),
            Call::SendFile => self.send_file(first32, second32, third, false),
            Call::SendFile64 => self.send_file(first32, second32, third, true),
            Call::Seconds => self.seconds(first),
            Call::TimeOfDay => self.time_of_day(first, second),
            Call::Clock => self.clock(first32, second, Shape::Long),
            Call::Clock64 => self.clock(first32, second, Shape::Wide),
        }.map(Outcome::Answer)
    }

    /// readv・writev の `count` 個の並びを `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 開いていない記述子なら EBADF、個数が 1024 を超えるか長さが符号つきの `long` に収まらなければ EINVAL、並びに触れられないか、利用者の番地の終わりを越える範囲があれば EFAULT
    /// - 後: 並びの順の範囲。長さの合計は一度に読み書きできる上限まで @test(sort_orders_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, bool, u64, u64) -> Result<Vec<Piece>, Failure>)]
    fn pieces(&mut self, opened: bool, at: u64, count: u64) -> Result<Vec<Piece>, Failure> {
        if !opened {
            return Err(Errno::BadDescriptor.into());
        }
        // Linux は、並びの個数を 32 ビットの数で受け取る。
        let count = low32(count);
        if count > VECTOR_LIMIT {
            return Err(Errno::Invalid.into());
        }
        let mut table = vec![0u8; host_len(count).saturating_mul(self.abi.word()).saturating_mul(2)];
        if self.memory.copy_in(at, &mut table)? < table.len() {
            return Err(Errno::BadAddress.into());
        }
        let words = self.abi.decode(&table);
        let table = words.as_chunks::<2>().0;
        let negative = |len: u64| match self.abi {
            Abi::I386 => low32(len).cast_signed() < 0,
            Abi::Arm64 => len.cast_signed() < 0,
        };
        if table.iter().any(|[_, len]| negative(*len)) {
            return Err(Errno::Invalid.into());
        }
        // 一つだけの並びは、長さを上限で切ってから、番地を確かめる。
        let alone = table.len() == 1;
        let mut pieces = Vec::with_capacity(table.len());
        let mut left = u64::from(TRANSFER_LIMIT);
        for &[start, len] in table {
            let cut = len.min(left);
            if !self.abi.reaches(start, if alone { cut } else { len }) {
                return Err(Errno::BadAddress.into());
            }
            left = left.saturating_sub(cut);
            pieces.push((start, cut));
        }
        Ok(pieces)
    }

    /// 範囲の全てが利用者の番地に収まることを、写す前に確かめる。
    ///
    /// # 契約
    /// - 拒む: 終わりを越える範囲があれば EFAULT
    /// - 後: `pieces` のどれも利用者の番地に収まる @test(sake-linux::arm64 arm64::programs_end_like_linux)
    ///
    /// 篩型で絞らない: 番地はどの値でも (確かめるだけ)
    #[flux_rs::spec(fn(&Self, &[Piece]) -> Result<(), Errno>)]
    fn reach(&self, pieces: &[Piece]) -> Result<(), Errno> {
        if pieces.iter().all(|(start, len)| self.abi.reaches(*start, *len)) { Ok(()) } else { Err(Errno::BadAddress) }
    }

    /// 記述子 `descriptor` から `pieces` へ読む。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら EBADF、利用者の番地の終わりを越える範囲があるか、一つ目の塊も写せなければ EFAULT、ホストが読めなければ `End::Host`
    /// - 後: 届いている分を、範囲の長さの合計まで写した長さ。入力が終わっていれば 0 @test(reading_consumes_the_input_in_order) @test(sort_orders_like_linux)
    /// - 変える: self.input, self.memory
    /// - 失敗: 変えうる self.input, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, &[Piece]) -> Result<u64, Failure>)]
    fn read(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u64, Failure> {
        if !matches!(direction(descriptor), Some(Direction::Read)) {
            return Err(Errno::BadDescriptor.into());
        }
        self.reach(pieces)?;
        let wanted = transfer(pieces.iter().fold(0u64, |sum, (_, len)| sum.saturating_add(*len)));
        if wanted == 0 {
            return Ok(0);
        }
        let arrived = self.input.arrived().map_err(|error| Failure::End(End::Host(error)))?;
        let data = arrived.get(..wanted).unwrap_or(arrived);
        let mut done = 0usize;
        for &(start, len) in pieces {
            let rest = data.get(done..).unwrap_or(&[]);
            let piece = rest.get(..transfer(len)).unwrap_or(rest);
            let copied = self.memory.copy_out(start, piece)?;
            done = done.saturating_add(copied);
            if copied < piece.len() {
                done = whole_pieces(done);
                if done == 0 {
                    return Err(Errno::BadAddress.into());
                }
                break;
            }
        }
        self.input.consume(done);
        Ok(len64(done))
    }

    /// `pieces` を記述子 `descriptor` へ書く。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら EBADF、利用者の番地の終わりを越える範囲があるか、一つ目の塊も読めなければ EFAULT、ホストが書けなければ `End::Host`
    /// - 後: ホストへ書いた長さ @test(sort_orders_like_linux)
    /// - 変える: self.host, self.memory
    /// - 失敗: 変えうる self.host, self.memory — 書く途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, &[Piece]) -> Result<u64, Failure>)]
    fn write(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u64, Failure> {
        let stream = output(descriptor)?;
        self.reach(pieces)?;
        let mut left = transfer(u64::MAX);
        let mut data = Vec::new();
        let mut whole = true;
        'pieces: for &(start, len) in pieces {
            let mut at = start;
            let mut rest = transfer(len).min(left);
            left = left.saturating_sub(rest);
            while rest > 0 {
                let mut piece = [0u8; PIPE_PIECE];
                let len = rest.min(PIPE_PIECE);
                let room = piece.get_mut(..len).unwrap_or(&mut []);
                let copied = self.memory.copy_in(at, room)?;
                data.extend(piece.iter().take(copied));
                if copied < len {
                    whole = false;
                    break 'pieces;
                }
                at = at.saturating_add(len64(len));
                rest = rest.saturating_sub(len);
            }
        }
        if !whole {
            data.truncate(whole_pieces(data.len()));
            if data.is_empty() {
                return Err(Errno::BadAddress.into());
            }
        }
        if !data.is_empty() {
            self.host.write(stream, &data).map_err(|error| Failure::End(End::Host(error)))?;
        }
        Ok(len64(data.len()))
    }

    /// uname(2)。機械の名前は AT_PLATFORM と同じ (i386 では `setarch i386` と同じく i686)。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: `at` に、65 バイトずつの六つの名前 (OS・機械の名前・版・組み立ての版・CPU・領域) @test(sort_orders_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<u64, Failure>)]
    fn name(&mut self, at: u64) -> Result<u64, Failure> {
        let mut names = Vec::with_capacity(UTS_FIELD.saturating_mul(6));
        for name in [c"Linux", c"sake", RELEASE, c"#1 SMP", self.abi.platform(), c"(none)"] {
            let end = names.len().saturating_add(UTS_FIELD);
            names.extend_from_slice(name.to_bytes());
            names.resize(end, 0);
        }
        if self.memory.copy_out(at, &names)? < names.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }
}

/// システムコール `number` の結果を、命令へ戻す形にする。
///
/// # 契約
/// - 拒む: 扱わない使い方なら `Unsupported::Use`、ホストか kome の失敗なら `End`
/// - 後: 失敗なら errno の負の数の答え、他は `result` @test(sake-linux calls::tests::errors_come_back_as_negative_numbers)
///
/// 篩型で絞らない: 番号はどの値でも (そのまま渡すだけ)
#[flux_rs::spec(fn(u32, Result<Outcome, Failure>) -> Result<Outcome, End>)]
pub(crate) fn settle(number: u32, result: Result<Outcome, Failure>) -> Result<Outcome, End> {
    match result {
        Ok(outcome) => Ok(outcome),
        Err(Failure::Errno(error)) => Ok(Outcome::Answer(answer(Err(error)))),
        Err(Failure::Unsupported(case)) => Err(End::Unsupported(Unsupported::Use { call: number, case })),
        Err(Failure::End(end)) => Err(end),
    }
}

/// 写し終えた `done` バイトのうち、パイプが転送したことにする長さ (塊の倍数)。
///
/// # 契約
/// - 後: `done` 以下で最も大きい [`PIPE_PIECE`] の倍数
#[flux_rs::spec(fn(usize[@n]) -> usize{v: v <= n})]
const fn whole_pieces(done: usize) -> usize {
    done.saturating_sub(done % PIPE_PIECE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_come_back_as_negative_numbers() {
        // 本物の Linux の番号 (asm-generic/errno-base.h・errno.h)。
        let numbers = [(Errno::NotPermitted, 1), (Errno::NoProcess, 3), (Errno::BadDescriptor, 9), (Errno::NoMemory, 12), (Errno::Access, 13), (Errno::BadAddress, 14), (Errno::Busy, 16), (Errno::Exists, 17), (Errno::NoDevice, 19), (Errno::Invalid, 22), (Errno::NotTerminal, 25), (Errno::NotSeekable, 29), (Errno::NoCall, 38)];
        for (error, number) in numbers {
            assert_eq!(answer(Err(error)), 0u64.wrapping_sub(number));
        }
        assert_eq!(answer(Ok(5)), 5);
    }

    #[test]
    fn transfers_are_cut_at_the_limit() {
        assert_eq!([0, 5, 0x7FFF_EFFF, 0x7FFF_F000, 0x1_0000_0001, u64::MAX].map(transfer), [0, 5, 0x7FFF_EFFF, 0x7FFF_F000, 0x7FFF_F000, 0x7FFF_F000]);
    }

    #[test]
    fn wide_identities_overflow_in_the_old_calls() {
        assert_eq!([0, 1000, 0xFFFF, 0x1_0000, u32::MAX].map(narrow), [0, 1000, 0xFFFF, 65534, 65534]);
        assert_eq!([0, 1000, 0xFFFF, 0x1_0000, 0x2_0005, u32::MAX].map(widen), [0, 1000, u32::MAX, 0, 5, u32::MAX]);
    }
}
