//! libSystem のホストを呼ぶ関数: stdio は引数をレジスタとスタックから読み、書くバイト列を作って記述子へ渡す。確保は匿名の
//! 対応づけを帳簿 ([`Heap`]) で分ける。
//!
//! 溜め方と確保の失敗と戻り値と errno は macOS の答え (kikizake の組 `dynamic`)。確かめていない形は対応範囲の外で止まる。

use sake_core::host::{Clock, Console, WallClock, Written};
use sake_files::store::Store;
use sake_files::Refusal;
use sake_guestmem::region::Region;
use sake_mac_core::calendar::{self, Tm, Zoned};
use sake_mac_core::format::{self, Arguments, Formatted, Unformatted};
use sake_mac_core::foundation::string;
use sake_mac_core::heap::Heap;
use sake_mac_core::number::{self, Number, Value};
use sake_mac_core::message::{line, message};
use sake_mac_core::thread::{Key, Keys};
use sake_mac_core::time::Moment;
use sake_mac_core::stdio::{Assertion, BUFFER, Buffer, Function};
use sake_mem::guest::len64;
use sake_geom::Span;
use sake_num::{Absent, Clamped as _, OrAbsent as _};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg, XmmReg};

mod math;
mod sorting;
mod streams;

use math::Libm;

use super::{Messaging, OUTPUT, Outcome, PIECE, Service, Stop, errno, stamp, xmm};
use crate::dynamic::LIBRARY;
use crate::end::{Case, End, Signal, Unsupported};
use crate::mman::{Failure as Unmapped, Request};
use crate::transfer::{self, Sink};

/// C の `EOF`。
const EOF: u64 = 0xFFFF_FFFF;
/// 一つの文字列の長さの上限。
const LONGEST: usize = format::LIMIT;
/// 帳簿に一度に足す長さ。
const ARENA: u64 = 1 << 20;
/// 確保の errno (ENOMEM)。
const NO_MEMORY: u8 = 12;
/// これ以上の長さは、どの macOS にも無いので NULL。
const NEVER: u64 = 1 << 62;
/// 確かめた長さの上限より大きく、[`NEVER`] より小さい長さは、確かめていない。
const MOST: u64 = 1 << 32;
/// 匿名の私的な対応づけの旗 (`MAP_ANON | MAP_PRIVATE`) と、読み書きの権限。
const ANONYMOUS: u32 = 0x1002;
const READ_WRITE: u32 = 3;

/// 一つのプロセスの libSystem の状態。
#[derive(Debug, Default)]
pub struct Libc {
    pub(super) heap: Heap,
    held: Buffer,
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
    /// 途中の `qsort`。比較関数の中の `qsort` は後ろに積む。
    sorts: Vec<sorting::Sorting>,
    /// `pthread_key_create` の鍵と値。
    keys: Keys,
    /// `rand` の最後の数。まだ呼んでいなければ 0。
    random: u32,
    /// `strerror` が文を返す入れ物の番地。まだ呼んでいなければ 0。
    described: u64,
    /// `gmtime_r` が `tm_zone` に指させる地域の名前の番地。まだ呼んでいなければ 0。
    zone: u64,
    /// `dirname` が親の名前を返す入れ物の番地。まだ呼んでいなければ 0。
    parent: u64,
    /// libobjc を読み込むコマンドの、Objective-C のランタイムの状態。
    pub(super) messaging: Option<Messaging>,
}

impl Libc {
    /// Objective-C のランタイムの状態。
    pub(crate) const fn messaging(&self) -> Option<&Messaging> {
        self.messaging.as_ref()
    }

    /// Objective-C のランタイムの状態。
    pub(crate) const fn messaging_mut(&mut self) -> Option<&mut Messaging> {
        self.messaging.as_mut()
    }

    /// `streams` の `FILE *` を持つ、何も書かず何も確保していない状態。
    pub(crate) fn new(streams: [(u64, u8); 2], input: u64, messaging: Option<Messaging>) -> Libc {
        // (標準入力は、開いたストリームの一つめ)
        Libc { streams, input, opened: vec![Some(streams::Stream::input(input))], messaging, ..Libc::default() }
    }
}

/// `strerror` の文の入れ物の大きさ (`NL_TEXTMAX`)。
const DESCRIPTION: u64 = 2048;

/// `gmtime_r` の地域の名前。
const UNIVERSAL: &[u8] = b"UTC\0";
/// `errno` の EOVERFLOW。
const OVERFLOW: u8 = 84;
/// `dirname` の入れ物の大きさ (`MAXPATHLEN`)。
const PATH_ROOM: u64 = 1024;

/// 基数の引数 (`int`)。
const fn base(register: u64) -> i32 {
    let [a, b, c, d, ..] = register.to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

/// `FILE *` の指すストリーム。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// 標準出力か標準エラー出力の記述子。
    Standard(i32),
    /// 開いたストリームの位置。
    Opened(usize),
}

/// 関数の終わり方。
enum Done {
    /// 戻り値。
    Value(u64),
    /// XMM0 に置く倍精度の戻り値のビット。
    Double(u64),
    /// `abort` する。
    Abort,
    /// ゲストの比較関数 `at` を二つの番地で呼ぶ。
    Compare {
        at: u64,
        left: u64,
        right: u64,
    },
}

/// 可変長引数の読み始め。
struct Call<'s> {
    cpu: &'s Cpu,
    registers: &'static [Reg],
    objects: Option<&'s Messaging>,
}

/// 呼び出しの引数。整数はレジスタの残りの次にスタック、小数は XMM の次にスタック (System V)。
struct Variadic<'c, 'a, 's, R, S, H, I> {
    service: &'c mut Service<'a, R, S, H, I>,
    cpu: &'s Cpu,
    registers: &'static [Reg],
    vectors: usize,
    stack: u64,
    /// `%@` のオブジェクトを読む所 (C の関数の書式には無い)。
    objects: Option<&'s Messaging>,
    /// 引数を読む途中の失敗 (書式の側には、読めなかったことだけを伝える)。
    failed: Option<Stop>,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Variadic<'_, '_, '_, R, S, H, I> {
    /// 読めた値。失敗は覚える。
    fn kept<T>(&mut self, read: Result<T, Stop>) -> Option<T> {
        match read {
            Ok(value) => Some(value),
            Err(stop) => {
                self.failed = Some(stop);
                None
            }
        }
    }

    fn stacked(&mut self) -> Option<u64> {
        let mut word = [0; 8];
        let read = self.service.memory.copy_in(self.service.files, self.stack, &mut word);
        let read = self.kept(read.map_err(Stop::from))?;
        self.stack = self.stack.wrapping_add(8);
        (read == word.len()).then(|| u64::from_le_bytes(word))
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Arguments for Variadic<'_, '_, '_, R, S, H, I> {
    fn integer(&mut self) -> Option<u64> {
        match self.registers.split_first() {
            Some((first, rest)) => {
                self.registers = rest;
                Some(self.cpu.reg(*first))
            }
            None => self.stacked(),
        }
    }

    fn double(&mut self) -> Option<u64> {
        // (引数の XMM は八つ)
        match XmmReg::ALL.get(..8).and_then(|registers| registers.get(self.vectors)) {
            Some(register) => {
                self.vectors = self.vectors.saturating_add(1);
                let [a, b, c, d, e, f, g, h, ..] = self.cpu.xmm(*register).to_le_bytes();
                Some(u64::from_le_bytes([a, b, c, d, e, f, g, h]))
            }
            None => self.stacked(),
        }
    }

    fn string(&mut self, at: u64, most: usize) -> Option<Vec<u8>> {
        let read = self.service.string(at, most);
        self.kept(read)
    }

    fn object(&mut self, at: u64) -> Option<Vec<u8>> {
        let messaging = self.objects?;
        let units = self.service.units(messaging, at);
        let units = self.kept(units)?;
        string::utf8(&units)
    }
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
            Ok(Done::Abort) => Ok(Outcome::Abort),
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
                    return Err(Stop::End(End::Signaled(Signal::Pipe)));
                }
            }
            Sink::Here => self.files.write(fd, data)?,
            Sink::At(offset) => self.files.write_at(fd, data, offset)?,
        }
        Ok(())
    }

    /// `__assert_rtn`: 標準エラー出力に書いてから `abort` する。`function` が -1 なら関数の名前を書かない。
    fn assertion(&mut self, function: u64, file: u64, line: u64, expression: u64) -> Result<Done, Stop> {
        let (expression, file) = (self.whole(expression)?, self.whole(file)?);
        let function = if function == u64::MAX { None } else { Some(self.whole(function)?) };
        let [a, b, c, d, ..] = line.to_le_bytes();
        let message = sake_mac_core::stdio::assertion(Assertion { expression: &expression, function: function.as_deref(), file: &file, line: i32::from_le_bytes([a, b, c, d]) });
        self.print(Target::Standard(2), &message)?;
        self.flush_all()?;
        Ok(Done::Abort)
    }

    /// `pthread_key_create(key, destructor)`。鍵を作り切った後は EAGAIN。
    ///
    /// (後始末の関数は、そのスレッドが `pthread_exit` などで終わるときに呼ぶもので、`exit` では呼ばない)
    fn create_key(&mut self, at: u64) -> Result<u64, Stop> {
        let Some(key) = self.libc.keys.create() else { return Ok(u64::from(errno(Refusal::WouldBlock))) };
        let data = key.0.to_le_bytes();
        if self.memory.copy_out(self.files, at, &data)? < data.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(0)
    }

    /// `rand()`。
    fn random(&mut self) -> u64 {
        // (`srand` をしていないときの始まりは 1)
        self.libc.random = sake_mac_core::random::next(self.libc.random.max(1));
        u64::from(self.libc.random)
    }

    /// `strerror(number)`: どの番号の文も、同じ一つの入れ物に返す。表に無い番号は errno に EINVAL を残す。
    fn describe(&mut self, number: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = number.to_le_bytes();
        let message = message(i32::from_le_bytes([a, b, c, d]));
        if self.libc.described == 0 {
            self.libc.described = self.allocate(DESCRIPTION)?;
        }
        let at = self.libc.described;
        self.store(at, &[&message.text[..], b"\0"].concat())?;
        if message.unknown {
            self.set_errno(errno(Refusal::Invalid))?;
        }
        Ok(at)
    }

    /// `perror(prefix)`: `errno` の文を標準エラー出力に書く。
    fn complain(&mut self, prefix: u64) -> Result<u64, Stop> {
        let held = self.take(LIBRARY.saturating_add(len64(sake_mac_core::libsystem::PAGE)), 4)?;
        let &[a, b, c, d] = held.as_slice() else { return Err(Stop::Unmeasured(Case::Address)) };
        let prefix = if prefix == 0 { None } else { Some(self.whole(prefix)?) };
        let text = line(prefix.as_deref(), &message(i32::from_le_bytes([a, b, c, d])));
        self.print(Target::Standard(2), &text)?;
        Ok(0)
    }

    /// 今の時刻。
    fn moment(&mut self) -> Moment {
        sake_mac_core::time::moment(self.host.wall().utc.saturating_sub(WallClock::EPOCH_1970))
    }

    /// `time(at)`
    fn time(&mut self, at: u64) -> Result<u64, Stop> {
        let seconds = self.moment().seconds;
        if at != 0 {
            self.store(at, &seconds.to_le_bytes())?;
        }
        Ok(seconds)
    }

    /// `gettimeofday(timeval, timezone)`
    fn time_of_day(&mut self, value: u64, zone: u64) -> Result<u64, Stop> {
        let Moment { seconds, microseconds } = self.moment();
        if value != 0 {
            self.store(value, &[&seconds.to_le_bytes()[..], &microseconds.to_le_bytes()].concat())?;
        }
        // (macOS のカーネルは地域を持たず、どちらの欄も 0)
        if zone != 0 {
            self.store(zone, &[0; 8])?;
        }
        Ok(0)
    }

    /// ゲストの `struct tm` を読む。
    fn fields(&mut self, at: u64) -> Result<(Tm, u64), Stop> {
        let held = self.take(at, calendar::SIZE)?;
        let bytes: &[u8; calendar::SIZE] = held.as_slice().try_into().map_err(|_| Stop::Unmeasured(Case::Address))?;
        let zone = bytes.last_chunk().map(|zone| u64::from_le_bytes(*zone)).ok_or(Stop::Unmeasured(Case::Address))?;
        Ok((Tm::read(bytes), zone))
    }

    /// 協定世界時の名前の番地。
    fn universal(&mut self) -> Result<u64, Stop> {
        if self.libc.zone == 0 {
            let at = self.allocate(len64(UNIVERSAL.len()))?;
            self.store(at, UNIVERSAL)?;
            self.libc.zone = at;
        }
        Ok(self.libc.zone)
    }

    /// `gmtime_r(time, tm)`。年が収まらなければ NULL と EOVERFLOW。
    fn broken_down(&mut self, time: u64, tm: u64) -> Result<u64, Stop> {
        let held = self.take(time, 8)?;
        let &[a, b, c, d, e, f, g, h] = held.as_slice() else { return Err(Stop::Unmeasured(Case::Address)) };
        let Some(fields) = calendar::broken_down(i64::from_le_bytes([a, b, c, d, e, f, g, h])) else {
            self.set_errno(OVERFLOW)?;
            return Ok(0);
        };
        let zone = self.universal()?;
        self.store(tm, &fields.write(zone))?;
        Ok(tm)
    }

    /// `timegm(tm)`: 秒を返し、欄を範囲の中に直して書き戻す。
    fn summed(&mut self, tm: u64) -> Result<u64, Stop> {
        let (fields, _) = self.fields(tm)?;
        // (受けない欄では構造体にも errno にも触らず、受けた呼び出しは EOVERFLOW を残す)
        let Some(seconds) = calendar::timegm(&fields) else { return Ok(u64::MAX) };
        self.set_errno(OVERFLOW)?;
        let fields = calendar::broken_down(seconds).ok_or(Stop::Unmeasured(Case::Format))?;
        let zone = self.universal()?;
        self.store(tm, &fields.write(zone))?;
        Ok(seconds.cast_unsigned())
    }

    /// `strftime(buffer, size, format, tm)`: 終わりの 0 まで入れば長さ、入らなければ入る分を書いて 0。
    fn dated(&mut self, buffer: u64, size: u64, format: u64, tm: u64) -> Result<u64, Stop> {
        let pattern = self.whole(format)?;
        let (fields, zone) = self.fields(tm)?;
        let zone = if zone == 0 { Vec::new() } else { self.whole(zone)? };
        let mut text = calendar::format(&pattern, Zoned { tm: fields, zone: &zone });
        let length = len64(text.len());
        text.push(0);
        let room = usize::try_from(size).map_err(|_| Stop::Unmeasured(Case::Format))?;
        text.truncate(room);
        self.store(buffer, &text)?;
        Ok(if length < size { length } else { 0 })
    }

    /// `dirname(path)`: どの道の親も、同じ一つの入れ物に返す。
    fn directory(&mut self, path: u64) -> Result<u64, Stop> {
        let path = if path == 0 { Vec::new() } else { self.whole(path)? };
        let mut parent = sake_mac_core::path::parent(&path);
        parent.push(0);
        if self.libc.parent == 0 {
            self.libc.parent = self.allocate(PATH_ROOM)?;
        }
        let at = self.libc.parent;
        self.store(at, &parent)?;
        Ok(at)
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
            Ok(_) => Err(Stop::Unmeasured(Case::Buffering)),
            Err(Stop::Errno(error)) if error == errno(Refusal::BadDescriptor) => self.set_errno(error),
            Err(other) => Err(other),
        }
    }

    /// 記述子 `fd` の標準のストリームへ `data` (stdio の受け取る一つ分) を書く。標準出力は溜め、標準エラー出力はすぐに書く。
    fn print_standard(&mut self, fd: i32, data: &[u8]) -> Result<(), Stop> {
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
            Err(Stop::Errno(error)) => self.set_errno(error).map(|()| EOF),
            Err(other) => Err(other),
        }
    }

    /// 書式を読んだ結果。`registers` は可変長引数の整数の残りのレジスタ。
    fn rendered(&mut self, cpu: &Cpu, at: u64, registers: &'static [Reg]) -> Result<Formatted, Stop> {
        let text = self.whole(at)?;
        // (溜める長さ以上の書式の、文字列でない所の分け方は確かめていない)
        if text.len() >= BUFFER {
            return Err(Stop::Unmeasured(Case::Buffering));
        }
        let call = Call { cpu, registers, objects: None };
        self.variadic(call, |arguments| format::format(&text, arguments))
    }

    /// `+[NSString stringWithFormat:]` の結果。可変長引数は R10・R8・R9 の次がスタック。
    pub(super) fn format_string<'s>(&mut self, cpu: &'s Cpu, text: &[u8], messaging: &'s Messaging) -> Result<Vec<u8>, Stop> {
        let call = Call { cpu, registers: &[Reg::R10, Reg::R8, Reg::R9], objects: Some(messaging) };
        self.variadic(call, |arguments| format::foundation(text, arguments))
    }

    /// `call` の可変長引数を読み口にして `write` で書く。
    fn variadic<'s, T>(&mut self, call: Call<'s>, write: impl for<'c, 'a> FnOnce(&mut Variadic<'c, 'a, 's, R, S, H, I>) -> Result<T, Unformatted>) -> Result<T, Stop> {
        let Call { cpu, registers, objects } = call;
        // (呼んだ直後の RSP は戻り先で、その上がスタックの引数)
        let stack = cpu.reg(Reg::Rsp).wrapping_add(8);
        let mut arguments = Variadic { service: self, cpu, registers, vectors: 0, stack, objects, failed: None };
        let written = write(&mut arguments);
        written.map_err(|refused| match (arguments.failed, refused) {
            (Some(stop), _) => stop,
            (None, Unformatted::Argument) => Stop::Unmeasured(Case::Address),
            (None, Unformatted::Directive | Unformatted::Long) => Stop::Unmeasured(Case::Format),
        })
    }

    /// 書式を読んで `target` へ書き、書いた長さを返す。
    fn formatted(&mut self, cpu: &Cpu, target: Target, at: u64, registers: &'static [Reg]) -> Result<u64, Stop> {
        let out = self.rendered(cpu, at, registers)?;
        for piece in out.pieces() {
            self.print(target, piece)?;
        }
        Ok(len64(out.bytes.len()))
    }

    /// 書式を読んで `buffer` の `size` バイトに、0 で終わるように書く。返すのは切る前の長さ。
    fn formatted_into(&mut self, cpu: &Cpu, buffer: u64, size: u64, at: u64, registers: &'static [Reg]) -> Result<u64, Stop> {
        let out = self.rendered(cpu, at, registers)?;
        let length = len64(out.bytes.len());
        if let Some(room) = size.checked_sub(1) {
            let kept = usize::try_from(room.min(length)).map_err(|_| Stop::Unmeasured(Case::Format))?;
            let mut text = out.bytes;
            text.truncate(kept);
            text.push(0);
            if self.memory.copy_out(self.files, buffer, &text)? < text.len() {
                return Err(Stop::Unmeasured(Case::Address));
            }
        }
        Ok(length)
    }

    /// `size` バイトの塊。置けなければ errno を書いて NULL (0)。
    pub(super) fn allocate(&mut self, size: u64) -> Result<u64, Stop> {
        if size >= NEVER {
            return self.set_errno(NO_MEMORY).map(|()| 0);
        }
        if size > MOST {
            return Err(Stop::Unmeasured(Case::Heap));
        }
        if let Some(at) = self.libc.heap.allocate(size) {
            return Ok(at);
        }
        // (長さは MOST 以下なので、頁に切り上げられる)
        let arena = size.max(ARENA).next_multiple_of(0x1000);
        let request = Request { at: 0, size: arena, protection: READ_WRITE, flags: ANONYMOUS, fd: -1, offset: 0 };
        match self.memory.map(self.files, request) {
            Ok(at) => self.libc.heap.add(Span { start: at, len: arena }),
            Err(Unmapped::Refused(_)) => return self.set_errno(NO_MEMORY).map(|()| 0),
            Err(other) => return Err(other.into()),
        }
        self.libc.heap.allocate(size).ok_or(Stop::Unmeasured(Case::Heap))
    }

    /// `at` から `size` バイトを 0 にする。
    pub(super) fn clear(&mut self, at: u64, size: u64) -> Result<(), Stop> {
        let zeros = [0; 0x1000];
        let mut done = 0;
        while done < size {
            let piece = usize::clamped(size.saturating_sub(done)).min(zeros.len());
            let data = zeros.get(..piece).absent(Absent::PastEnd, &zeros);
            if self.memory.copy_out(self.files, at.wrapping_add(done), data)? < data.len() {
                return Err(Stop::Unmeasured(Case::Address));
            }
            done = done.saturating_add(len64(data.len()));
        }
        Ok(())
    }

    fn reallocate(&mut self, at: u64, size: u64) -> Result<u64, Stop> {
        if at == 0 {
            return self.allocate(size);
        }
        let old = self.libc.heap.size_of(at).ok_or(Stop::Unmeasured(Case::Heap))?;
        let new = self.allocate(size)?;
        if new != 0 {
            let kept = usize::try_from(old.min(size)).map_err(|_| Stop::Unmeasured(Case::Heap))?;
            let data = self.take(at, kept)?;
            if data.len() < kept || self.memory.copy_out(self.files, new, &data)? < data.len() {
                return Err(Stop::Unmeasured(Case::Address));
            }
            self.libc.heap.release(at);
        }
        Ok(new)
    }

    /// `at` の文字列の先頭の数を読んで値を返し、`end` があれば読み終えた番地を書く。
    fn converted(&mut self, at: u64, end: Option<u64>, base: i32, value: fn(Number) -> Value) -> Result<u64, Stop> {
        let text = self.whole(at)?;
        let number = number::read(&text, base);
        if let Some(end) = end.filter(|end| *end != 0) {
            let past = at.wrapping_add(len64(number.end)).to_le_bytes();
            if self.memory.copy_out(self.files, end, &past)? < past.len() {
                return Err(Stop::Unmeasured(Case::Address));
            }
        }
        let value = value(number);
        if let Some(error) = value.errno {
            self.set_errno(error)?;
        }
        Ok(value.bits)
    }

    /// `strdup`: 文字列と 0 の写し。
    fn duplicate(&mut self, at: u64) -> Result<u64, Stop> {
        let mut text = self.whole(at)?;
        text.push(0);
        let copy = self.allocate(len64(text.len()))?;
        if copy != 0 && self.memory.copy_out(self.files, copy, &text)? < text.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(copy)
    }

    /// ゲストの 8 バイト。
    fn word(&mut self, at: u64) -> Result<u64, Stop> {
        let mut word = [0; 8];
        if self.memory.copy_in(self.files, at, &mut word)? < word.len() {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(u64::from_le_bytes(word))
    }

    /// `getenv`: 環境の並びの「名前=値」のうち、名前が `at` の文字列の `=` の手前と同じ最初の値の番地。無ければ NULL。
    fn variable(&mut self, at: u64) -> Result<u64, Stop> {
        let mut name = self.whole(at)?;
        // (macOS は名前を最初の `=` で切る)
        if let Some(cut) = name.iter().position(|byte| *byte == b'=') {
            name.truncate(cut);
        }
        let slot = LIBRARY.saturating_add(len64(sake_mac_core::libsystem::PAGE.saturating_add(sake_mac_core::libsystem::ENVIRONMENT)));
        let mut entry = self.word(slot)?;
        loop {
            let text = self.word(entry)?;
            if text == 0 {
                return Ok(0);
            }
            let value = len64(name.len()).saturating_add(1);
            let known = self.string(text, name.len().saturating_add(1))?;
            if known.strip_prefix(name.as_slice()) == Some(b"=") {
                return Ok(text.wrapping_add(value));
            }
            entry = entry.wrapping_add(8);
        }
    }

    fn hosted(&mut self, cpu: &Cpu, function: Function) -> Result<Done, Stop> {
        // (libSystem の関数は、四つめの引数を R10 に移して呼ぶ)
        let [first, second, third, fourth] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10].map(|reg| cpu.reg(reg));
        if let Function::Sort | Function::Sorted = function {
            return if function == Function::Sort { self.sort_start(first, second, third, fourth) } else { self.sort_next(first) };
        }
        if function == Function::Assert {
            return self.assertion(first, second, third, fourth);
        }
        let value = match function {
            Function::Printf => self.formatted(cpu, Target::Standard(1), first, &[Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9]),
            Function::Fprintf => {
                let target = self.writable(first)?;
                self.formatted(cpu, target, second, &[Reg::Rdx, Reg::R10, Reg::R8, Reg::R9])
            }
            Function::Puts => {
                // (文字列と改行は別の一つ分)
                let text = self.whole(first)?;
                self.print_standard(1, &text)?;
                self.print_standard(1, b"\n")?;
                Ok(u64::from(b'\n'))
            }
            Function::Fputs => {
                let target = self.stream(second)?;
                let text = self.whole(first)?;
                if !self.writes(target)? {
                    return self.set_errno(errno(Refusal::BadDescriptor)).map(|()| Done::Value(EOF));
                }
                self.print(target, &text)?;
                Ok(len64(text.len()))
            }
            Function::Putchar => {
                let [byte, ..] = first.to_le_bytes();
                self.print_standard(1, &[byte])?;
                Ok(u64::from(byte))
            }
            Function::Fputc => {
                let target = self.writable(second)?;
                let [byte, ..] = first.to_le_bytes();
                self.print(target, &[byte])?;
                Ok(u64::from(byte))
            }
            Function::Fwrite => {
                let target = self.writable(fourth)?;
                let total = second.checked_mul(third).and_then(|total| usize::try_from(total).ok()).filter(|total| *total <= LONGEST);
                let total = total.ok_or(Stop::Unmeasured(Case::Format))?;
                if total == 0 {
                    return Ok(Done::Value(0));
                }
                let data = self.take(first, total)?;
                if data.len() < total {
                    return Err(Stop::Unmeasured(Case::Address));
                }
                self.print(target, &data)?;
                Ok(third)
            }
            Function::Fflush => self.fflush(first),
            // (終わる前の書き出し。失敗しても終わり方は変わらない)
            Function::Flush => self.flush_all().map(|()| u64::from(function.number())),
            // (macOS は溜めた分を書かずに終わる)
            Function::Smashed => Ok(u64::from(function.number())),
            Function::Malloc => self.allocate(first),
            Function::Calloc => match first.checked_mul(second) {
                Some(total) => {
                    let at = self.allocate(total)?;
                    if at != 0 {
                        self.clear(at, total)?;
                    }
                    Ok(at)
                }
                None => self.set_errno(NO_MEMORY).map(|()| 0),
            },
            Function::Realloc => self.reallocate(first, second),
            Function::Free => {
                // (塊でない番地を返すと、溜めた分を書いて `abort` する)
                if first != 0 && !self.libc.heap.release(first) {
                    self.flush_all()?;
                    return Ok(Done::Abort);
                }
                Ok(0)
            }
            Function::Snprintf => self.formatted_into(cpu, first, second, third, &[Reg::R10, Reg::R8, Reg::R9]),
            Function::Sprintf => self.formatted_into(cpu, first, u64::MAX, second, &[Reg::Rdx, Reg::R10, Reg::R8, Reg::R9]),
            Function::Strtol => self.converted(first, Some(second), base(third), Number::signed),
            Function::Strtoul => self.converted(first, Some(second), base(third), Number::unsigned),
            Function::Atol => self.converted(first, None, 10, Number::signed),
            // (`atoi` は `int` に切り詰める)
            Function::Atoi => self.converted(first, None, 10, Number::signed).map(|value| value & u64::from(u32::MAX)),
            Function::Strdup => self.duplicate(first),
            Function::Getenv => self.variable(first),
            Function::Fopen => self.open_stream(first, second),
            Function::Fdopen => self.adopt_stream(first, second),
            Function::Fclose => self.close_stream(first),
            Function::Fileno => self.descriptor(first),
            Function::Atexit => {
                self.libc.handlers.push(first);
                Ok(0)
            }
            Function::Getchar => self.get(self.libc.input),
            Function::Ungetc => self.unget(first, second),
            // (上で返している)
            Function::Sort | Function::Sorted => Err(Stop::End(crate::end::state("qsort の呼び出し"))),
            Function::Assert => Err(Stop::End(crate::end::state("assert の呼び出し"))),
            Function::NextHandler => Ok(self.libc.handlers.pop().absent(Absent::Empty, 0)),
            Function::Fgetc => self.get(first),
            Function::Fgets => self.line(first, second, third),
            Function::Fread => self.fread(first, second, third, fourth),
            Function::Fseek => self.position(first, second, third),
            Function::Ftell => self.tell(first),
            Function::Feof => self.indicator(first, |stream| stream.ended),
            Function::Ferror => self.indicator(first, |stream| stream.failed),
            Function::Clearerr => self.clear_indicators(first),
            Function::KeyCreate => self.create_key(first),
            Function::SetSpecific => Ok(if self.libc.keys.set(Key(first), second) { 0 } else { u64::from(errno(Refusal::Invalid)) }),
            // (作っていない鍵の場所には、何も置かれていない)
            Function::GetSpecific => Ok(self.libc.keys.get(Key(first)).absent(Absent::NotFound, 0)),
            Function::Rand => Ok(self.random()),
            Function::Strerror => self.describe(first),
            Function::Perror => self.complain(first),
            Function::Time => self.time(first),
            Function::Gettimeofday => self.time_of_day(first, second),
            Function::Gmtime => self.broken_down(first, second),
            Function::Timegm => self.summed(first),
            Function::Strftime => self.dated(first, second, third, fourth),
            Function::Dirname => self.directory(first),
            Function::Fma => return self.math(cpu, Libm::Fma),
            Function::Fmod => return self.math(cpu, Libm::Fmod),
            Function::Remainder => return self.math(cpu, Libm::Remainder),
            Function::Frexp => return self.math(cpu, Libm::Frexp),
            Function::Ldexp => return self.math(cpu, Libm::Ldexp),
            Function::Scalbln => return self.math(cpu, Libm::Scalbln),
            Function::Scalb => return self.math(cpu, Libm::Scalb),
            Function::Modf => return self.math(cpu, Libm::Modf),
            Function::Nextafter => return self.math(cpu, Libm::Nextafter),
            Function::Nexttoward => return self.math(cpu, Libm::Nexttoward),
            Function::Fdim => return self.math(cpu, Libm::Fdim),
            Function::Logb => return self.math(cpu, Libm::Logb),
        }?;
        Ok(Done::Value(value))
    }
}
