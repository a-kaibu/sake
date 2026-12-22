//! i386 の Linux のシステムコール: `int 0x80` の EAX の番号と、EBX・ECX・EDX・ESI・EDI・EBP の引数。答えは EAX に戻り、
//! 失敗は errno の負の数になる。

use sake::guest::host_len;
use sake::host::{Clock, Console, Control, Stream};
use sake_cpu::{Cpu, Reg};
use sake_guestmem::region::Region;

use crate::end::{Case, End, Signal, Unsupported, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Direction, Failure, ProcessMemory};
use crate::signals::Signals;
use crate::segments::{RECORD, Reloaded, Segments, UserDesc};
use crate::thread::Thread;

mod poll;
mod runtime;
mod signal;
mod time;

use self::time::Shape;

/// 割り込みの番号 (`int 0x80`)。
pub const VECTOR: u8 = 0x80;
/// 名乗るカーネルの版 (uname の release)。システムコールの表の大きさ [`LAST_CALL`] もこの版のもの。
pub const RELEASE: &str = "6.8.0";
/// [`RELEASE`] の i386 の最後のシステムコールの番号。これより大きい番号は ENOSYS。
const LAST_CALL: u32 = 461;
/// 一度に読み書きできる長さの上限 (MAX_RW_COUNT)。
const TRANSFER_LIMIT: u32 = 0x7FFF_F000;
/// readv・writev の並びの数の上限 (UIO_MAXIOV)。
const VECTOR_LIMIT: u32 = 1024;
/// パイプが一度に写す長さ。途中で触れられない番地に当たると、写し終えたこの長さの倍数だけが転送される。
const PIPE_PIECE: usize = 4096;
/// set_robust_list の並びの頭の長さ (i386 の robust_list_head)。
const ROBUST_HEAD: u32 = 12;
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
    /// mmap2。
    Map,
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
    /// set_thread_area。
    SetThreadArea,
    /// get_thread_area。
    GetThreadArea,
    /// set_tid_address。
    ThreadAddress,
    /// set_robust_list。
    RobustList,
    /// ioctl。
    Control,
    /// poll。
    Poll,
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
    /// getrlimit (値の上限が符号つきの 32 ビットの、古いもの)。
    OldLimit,
    /// ugetrlimit。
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
    /// clock_gettime。
    Clock,
    /// clock_gettime64。
    Clock64,
}

impl Call {
    /// 番号 `number` のシステムコール。
    ///
    /// # 契約
    /// - 拒む: 実装していない番号なら `None`
    /// - 後: i386 の番号 `number` のシステムコール @test(sort_orders_like_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Option<Call>)]
    pub const fn numbered(number: u32) -> Option<Call> {
        Some(match number {
            1 | 252 => Call::Exit,
            3 => Call::Read,
            4 => Call::Write,
            13 => Call::Seconds,
            20 | 224 => Call::Process,
            23 => Call::SetUser16,
            24 | 49 => Call::User16,
            45 => Call::Break,
            46 => Call::SetGroup16,
            47 | 50 => Call::Group16,
            54 => Call::Control,
            64 => Call::Parent,
            76 => Call::OldLimit,
            78 => Call::TimeOfDay,
            91 => Call::Unmap,
            122 => Call::Name,
            125 => Call::Protect,
            145 => Call::ReadVector,
            146 => Call::WriteVector,
            168 => Call::Poll,
            172 => Call::ProcessControl,
            174 => Call::SignalAction,
            175 => Call::SignalMask,
            186 => Call::SignalStack,
            187 => Call::SendFile,
            191 => Call::Limit,
            192 => Call::Map,
            199 | 201 => Call::User,
            200 | 202 => Call::Group,
            213 => Call::SetUser,
            214 => Call::SetGroup,
            239 => Call::SendFile64,
            243 => Call::SetThreadArea,
            244 => Call::GetThreadArea,
            258 => Call::ThreadAddress,
            265 => Call::Clock,
            311 => Call::RobustList,
            340 => Call::Limits,
            355 => Call::Random,
            386 => Call::Restartable,
            403 => Call::Clock64,
            _ => return None,
        })
    }
}

/// システムコールを処理した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 答えを書いて続ける。
    Continue,
    /// プロセスが終わる。値は終了コード。
    Exit(u8),
    /// 捕まえられないシグナルで終わる。
    Killed(Signal),
}

/// 答えの EAX。
///
/// # 契約
/// - 後: 成功なら値、失敗なら errno の負の数 @test(sake-linux calls::tests::errors_come_back_as_negative_numbers)
///
/// 篩型で絞らない: 答えはどの値でも (そのまま渡すだけ)
#[flux_rs::spec(fn(Result<u32, Errno>) -> u32)]
const fn answer(result: Result<u32, Errno>) -> u32 {
    match result {
        Ok(value) => value,
        Err(error) => error.number().wrapping_neg(),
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
#[flux_rs::spec(fn(u32, u32) -> Result<u32, Failure>)]
const fn control(descriptor: u32, command: u32) -> Result<u32, Failure> {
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
type Piece = (u32, u32);

/// システムコールが使うもの。
pub(crate) struct Service<'a, R, H, I> {
    /// ゲストのメモリ。
    pub memory: &'a mut ProcessMemory<R>,
    /// ホスト。
    pub host: &'a mut H,
    /// 標準入力。
    pub input: &'a mut I,
    /// スレッドが自分について持つもの。
    pub thread: &'a mut Thread,
    /// スレッドの記述子。
    pub segments: &'a mut Segments,
    /// シグナルの設定。
    pub signals: &'a mut Signals,
}

impl<R: Region, H: Clock + Console + Control, I: Input> Service<'_, R, H, I> {
    /// `cpu` の求めるシステムコールを処理し、答えを EAX に書く。
    ///
    /// # 契約
    /// - 拒む: 実装していない番号と扱わない使い方は `Unsupported`、ホストか kome の失敗なら `End`
    /// - 後: 終わるシステムコールなら終了コード、他は EAX に答えを書いて続ける @test(sort_orders_like_linux)
    /// - 変える: cpu, self.host, self.input, self.memory, self.segments, self.signals, self.thread
    /// - 失敗: 変えうる cpu, self.host, self.input, self.memory, self.segments, self.signals, self.thread — 処理の途中で止まる @test(sake-linux::run unknown_calls_stop_with_their_number)
    pub fn call(&mut self, cpu: &mut Cpu) -> Result<Outcome, End> {
        let number = cpu.reg(Reg::Eax);
        let [first, second, third, fourth, fifth] = [Reg::Ebx, Reg::Ecx, Reg::Edx, Reg::Esi, Reg::Edi].map(|reg| cpu.reg(reg));
        let Some(call) = Call::numbered(number) else {
            if number > LAST_CALL {
                cpu.set_reg(Reg::Eax, answer(Err(Errno::NoCall)));
                return Ok(Outcome::Continue);
            }
            return Err(End::Unsupported(Unsupported::Call(number)));
        };
        let result = match call {
            Call::Exit => {
                let [code, ..] = first.to_le_bytes();
                return Ok(Outcome::Exit(code));
            }
            Call::Read => self.read(first, &[(second, third)]),
            Call::ReadVector => self.pieces(direction(first).is_some(), second, third).and_then(|pieces| self.read(first, &pieces)),
            Call::Write => self.write(first, &[(second, third)]),
            Call::WriteVector => self.pieces(direction(first).is_some(), second, third).and_then(|pieces| self.write(first, &pieces)),
            Call::Break => self.memory.set_break(first).map_err(Failure::End),
            Call::Map => self.memory.map(first, second, third, fourth, direction(fifth)),
            Call::Unmap => self.memory.unmap(first, second),
            Call::Protect => self.memory.protect(first, second, third),
            Call::Name => self.name(first),
            // set_tid_address の答えもスレッドの番号。覚えた番地に 0 を書くのは、同じメモリを使う他のスレッドが残っているときだけ (スレッドは一つ)。
            Call::Process | Call::ThreadAddress => Ok(self.thread.identity().process),
            Call::Parent => Ok(self.thread.identity().parent),
            Call::User16 => Ok(narrow(self.thread.identity().user)),
            Call::Group16 => Ok(narrow(self.thread.identity().group)),
            Call::User => Ok(self.thread.identity().user),
            Call::Group => Ok(self.thread.identity().group),
            Call::SetThreadArea => self.set_thread_area(cpu, first),
            Call::GetThreadArea => self.get_thread_area(first),
            // 並びは、プロセスの外と分け合うメモリの鍵を、持ち主が終わったと印すために読まれる (分け合うメモリは無い)。
            Call::RobustList => if second == ROBUST_HEAD { Ok(0) } else { Err(Errno::Invalid.into()) },
            Call::Control => control(first, second),
            Call::Poll => self.poll(first, second, third),
            Call::SignalAction => self.signal_action(first, second, third, fourth),
            Call::SignalMask => self.signal_mask(first, second, third, fourth),
            Call::SignalStack => self.signal_stack(cpu.reg(Reg::Esp), first, second),
            Call::SetUser16 => self.thread.set_user(widen(first)).map_err(Failure::from),
            Call::SetGroup16 => self.thread.set_group(widen(first)).map_err(Failure::from),
            Call::SetUser => self.thread.set_user(first).map_err(Failure::from),
            Call::SetGroup => self.thread.set_group(first).map_err(Failure::from),
            Call::Random => self.random(first, second, third),
            Call::OldLimit => self.limit(first, second, i32::MAX.cast_unsigned()),
            Call::Limit => self.limit(first, second, u32::MAX),
            Call::Limits => self.limits(first, second, third, fourth),
            Call::ProcessControl => self.process_control(first, second),
            Call::Restartable => match self.restartable(first, second, third, fourth) {
                Ok(Outcome::Continue) => Ok(0),
                Ok(end @ (Outcome::Exit(_) | Outcome::Killed(_))) => return Ok(end),
                Err(failure) => Err(failure),
            },
            Call::SendFile => self.send_file(first, second, third, false),
            Call::SendFile64 => self.send_file(first, second, third, true),
            Call::Seconds => self.seconds(first),
            Call::TimeOfDay => self.time_of_day(first, second),
            Call::Clock => self.clock(first, second, Shape::Narrow),
            Call::Clock64 => self.clock(first, second, Shape::Wide),
        };
        let result = match result {
            Ok(value) => Ok(value),
            Err(Failure::Errno(error)) => Err(error),
            Err(Failure::Unsupported(case)) => return Err(End::Unsupported(Unsupported::Use { call: number, case })),
            Err(Failure::End(end)) => return Err(end),
        };
        cpu.set_reg(Reg::Eax, answer(result));
        Ok(Outcome::Continue)
    }

    /// readv・writev の `count` 個の並びを `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 開いていない記述子なら EBADF、個数が 1024 を超えるか長さが符号つきの 32 ビットに収まらなければ EINVAL、並びに触れられなければ EFAULT
    /// - 後: 並びの順の範囲。長さの合計は一度に読み書きできる上限まで @test(sort_orders_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, bool, u32, u32) -> Result<Vec<Piece>, Failure>)]
    fn pieces(&mut self, opened: bool, at: u32, count: u32) -> Result<Vec<Piece>, Failure> {
        if !opened {
            return Err(Errno::BadDescriptor.into());
        }
        if count > VECTOR_LIMIT {
            return Err(Errno::Invalid.into());
        }
        let mut table = vec![0u8; host_len(count).saturating_mul(8)];
        if self.memory.copy_in(at, &mut table)? < table.len() {
            return Err(Errno::BadAddress.into());
        }
        let mut words = table.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word));
        let mut pieces = Vec::with_capacity(host_len(count));
        let mut left = TRANSFER_LIMIT;
        while let (Some(start), Some(len)) = (words.next(), words.next()) {
            if i32::try_from(len).is_err() {
                return Err(Errno::Invalid.into());
            }
            let len = len.min(left);
            left = left.saturating_sub(len);
            pieces.push((start, len));
        }
        Ok(pieces)
    }

    /// 記述子 `descriptor` から `pieces` へ読む。
    ///
    /// # 契約
    /// - 拒む: 読めない記述子なら EBADF、一つ目の塊も写せなければ EFAULT、ホストが読めなければ `End::Host`
    /// - 後: 届いている分を、範囲の長さの合計まで写した長さ。入力が終わっていれば 0 @test(reading_consumes_the_input_in_order) @test(sort_orders_like_linux)
    /// - 変える: self.input, self.memory
    /// - 失敗: 変えうる self.input, self.memory — 写す途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, &[Piece]) -> Result<u32, Failure>)]
    fn read(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u32, Failure> {
        if !matches!(direction(descriptor), Some(Direction::Read)) {
            return Err(Errno::BadDescriptor.into());
        }
        let wanted = pieces.iter().fold(0u32, |sum, (_, len)| sum.saturating_add(*len)).min(TRANSFER_LIMIT);
        if wanted == 0 {
            return Ok(0);
        }
        let arrived = self.input.arrived().map_err(|error| Failure::End(End::Host(error)))?;
        let data = arrived.get(..host_len(wanted)).unwrap_or(arrived);
        let mut done = 0usize;
        for &(start, len) in pieces {
            let rest = data.get(done..).unwrap_or(&[]);
            let piece = rest.get(..host_len(len)).unwrap_or(rest);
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
        u32::try_from(done).map_err(|_| state("上限を超えた転送").into())
    }

    /// `pieces` を記述子 `descriptor` へ書く。
    ///
    /// # 契約
    /// - 拒む: 書けない記述子なら EBADF、一つ目の塊も読めなければ EFAULT、ホストが書けなければ `End::Host`
    /// - 後: ホストへ書いた長さ @test(sort_orders_like_linux)
    /// - 変える: self.host, self.memory
    /// - 失敗: 変えうる self.host, self.memory — 書く途中で止まる
    ///
    /// 篩型で絞らない: 引数はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32, &[Piece]) -> Result<u32, Failure>)]
    fn write(&mut self, descriptor: u32, pieces: &[Piece]) -> Result<u32, Failure> {
        let stream = output(descriptor)?;
        let mut left = TRANSFER_LIMIT;
        let mut data = Vec::new();
        let mut whole = true;
        'pieces: for &(start, len) in pieces {
            let mut at = start;
            let mut rest = len.min(left);
            left = left.saturating_sub(rest);
            while rest > 0 {
                let mut piece = [0u8; PIPE_PIECE];
                let len = host_len(rest).min(PIPE_PIECE);
                let room = piece.get_mut(..len).unwrap_or(&mut []);
                let copied = self.memory.copy_in(at, room)?;
                data.extend(piece.iter().take(copied));
                if copied < len {
                    whole = false;
                    break 'pieces;
                }
                let step = u32::try_from(len).map_err(|_| state("塊の長さ"))?;
                at = at.wrapping_add(step);
                rest = rest.saturating_sub(step);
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
        u32::try_from(data.len()).map_err(|_| state("上限を超えた転送").into())
    }

    /// set_thread_area(2)。
    ///
    /// # 契約
    /// - 拒む: 読めない番地か、選んだ番号を書けない番地なら EFAULT。記述子が正しくないか番号が範囲の外なら EINVAL、空きが無ければ ESRCH。読み直したセグメントが番地の全てを同じに読み書きできなければ扱わない使い方
    /// - 後: `at` の user_desc の記述子を書く。番号が -1 なら空きを選んで `at` へ書く @test(thread_areas_match_linux)
    /// - 変える: cpu, self.memory, self.segments
    /// - 失敗: 変えうる cpu, self.memory, self.segments — スタックを伸ばすか番号を書いた後で断り、記述子を書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, &mut Cpu, u32) -> Result<u32, Failure>)]
    fn set_thread_area(&mut self, cpu: &mut Cpu, at: u32) -> Result<u32, Failure> {
        let mut bytes = [0; RECORD];
        if self.memory.copy_in(at, &mut bytes)? < RECORD {
            return Err(Errno::BadAddress.into());
        }
        let desc = UserDesc::read(&bytes);
        let entry = self.segments.choose(desc)?;
        if entry != desc.entry && self.memory.copy_out(at, &entry.to_le_bytes())? < 4 {
            return Err(Errno::BadAddress.into());
        }
        match self.segments.write(cpu, entry, desc)? {
            Reloaded::Whole => Ok(0),
            Reloaded::Partial => Err(Failure::Unsupported(Case::PartialSegment)),
        }
    }

    /// get_thread_area(2)。
    ///
    /// # 契約
    /// - 拒む: 番号を読めないか答えを書けない番地なら EFAULT、番号が範囲の外なら EINVAL
    /// - 後: `at` の番号の記述子を `at` へ書く @test(thread_areas_match_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, Failure>)]
    fn get_thread_area(&mut self, at: u32) -> Result<u32, Failure> {
        let mut entry = [0; 4];
        if self.memory.copy_in(at, &mut entry)? < entry.len() {
            return Err(Errno::BadAddress.into());
        }
        let desc = self.segments.read(u32::from_le_bytes(entry))?;
        if self.memory.copy_out(at, &desc.bytes())? < RECORD { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// uname(2)。`setarch i386` と同じく、機械の名前は i686。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: `at` に、65 バイトずつの六つの名前 (OS・機械の名前・版・組み立ての版・CPU・領域) @test(sort_orders_like_linux)
    /// - 変える: self.memory
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<u32, Failure>)]
    fn name(&mut self, at: u32) -> Result<u32, Failure> {
        let mut names = Vec::with_capacity(UTS_FIELD.saturating_mul(6));
        for name in ["Linux", "sake", RELEASE, "#1 SMP", "i686", "(none)"] {
            let end = names.len().saturating_add(UTS_FIELD);
            names.extend_from_slice(name.as_bytes());
            names.resize(end, 0);
        }
        if self.memory.copy_out(at, &names)? < names.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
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
            assert_eq!(answer(Err(error)), 0u32.wrapping_sub(number));
        }
        assert_eq!(answer(Ok(5)), 5);
    }

    #[test]
    fn wide_identities_overflow_in_the_old_calls() {
        assert_eq!([0, 1000, 0xFFFF, 0x1_0000, u32::MAX].map(narrow), [0, 1000, 0xFFFF, 65534, 65534]);
        assert_eq!([0, 1000, 0xFFFF, 0x1_0000, 0x2_0005, u32::MAX].map(widen), [0, 1000, u32::MAX, 0, 5, u32::MAX]);
    }
}
