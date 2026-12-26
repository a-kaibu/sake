//! libSystem の stdio の関数の呼び出し: 引数をレジスタとスタックから読み、書くバイト列を作って記述子へ渡す。
//!
//! 溜め方と戻り値と errno は macOS の答え (kikizake の組 `dynamic`)。確かめていない形は対応範囲の外で止まる。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_files::Refusal;
use sake_guestmem::region::Region;
use sake_mac_core::format::{self, Arguments, Unformatted};
use sake_mac_core::stdio::{BUFFER, Buffer, Function};
use sake_mem::guest::len64;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg, XmmReg};

use super::{OUTPUT, PIECE, Service, Stop, errno, stamp};
use crate::dynamic::LIBRARY;
use crate::end::{Case, End, Unsupported};
use crate::transfer::{self, Sink};

/// C の `EOF`。
const EOF: u64 = 0xFFFF_FFFF;
/// 一つの文字列の長さの上限。
const LONGEST: usize = format::LIMIT;

/// 一つのプロセスの stdio の状態。
#[derive(Debug, Default)]
pub struct Stdio {
    held: Buffer,
    /// 標準出力の入れ物を作った (最初に書くとき)。
    made: bool,
    /// `FILE *` の値と、その記述子。
    streams: [(u64, u8); 2],
}

impl Stdio {
    /// `streams` の `FILE *` を持つ、何も書いていない状態。
    pub(crate) fn new(streams: [(u64, u8); 2]) -> Stdio {
        Stdio { streams, ..Stdio::default() }
    }
}

/// 呼び出しの引数。整数はレジスタの残りの次にスタック、小数は XMM の次にスタック (System V)。
struct Variadic<'c, 'a, 's, R, S, H, I> {
    service: &'c mut Service<'a, R, S, H, I>,
    cpu: &'s Cpu,
    registers: &'static [Reg],
    vectors: usize,
    stack: u64,
    /// 溜める長さ以上の文字列があった。
    long: bool,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Variadic<'_, '_, '_, R, S, H, I> {
    fn stacked(&mut self) -> Option<u64> {
        let mut word = [0; 8];
        let read = self.service.memory.copy_in(self.service.files, self.stack, &mut word).ok()?;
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
        let text = self.service.string(at, most).ok()?;
        self.long |= text.len() >= BUFFER;
        Some(text)
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// libSystem の stdio の関数 `number` を呼び、戻り値を RAX に置く。
    ///
    /// # 契約
    /// - 拒む: 知らない番号と、確かめていない形は `Unsupported` @test(sake-mac::stdio what_was_not_measured_stops)
    /// - 後: 溜めて書くバイト列・戻り値・errno は macOS と同じ @test(sake-mac::stdio printing_matches_the_model)
    /// - 変える: cpu, self
    /// - 失敗: 変えうる cpu, self — 処理の途中で止まる
    pub(super) fn library_call(&mut self, cpu: &mut Cpu, number: u32) -> Result<(), End> {
        let function = Function::from_number(number).ok_or(End::Unsupported(Unsupported::Call(number)))?;
        self.files.set_now(stamp(self.host.wall()));
        self.memory.settle(self.files)?;
        let answer = self.stdio_function(cpu, function);
        let answer = self.memory.follow(self.files).map_err(Stop::from).and(answer);
        match answer {
            Ok(value) => {
                // (書き出しと確認は、呼んだ側の引数を残すため RAX だけを変える)
                cpu.set_reg(Reg::Rax, value);
                Ok(())
            }
            Err(Stop::Unmeasured(case)) => Err(End::Unsupported(Unsupported::Use(number, case))),
            Err(Stop::End(end)) => Err(end),
            // (番地や記述子の失敗が、呼び出しの途中で起きた形は確かめていない)
            Err(Stop::Errno(_)) => Err(End::Unsupported(Unsupported::Use(number, Case::Buffering))),
        }
    }

    /// `at` からの、0 の手前まで (`most` バイトまで)。
    fn string(&mut self, at: u64, most: usize) -> Result<Vec<u8>, Stop> {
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

    /// `FILE *` の指す記述子。
    fn stream(&self, value: u64) -> Result<i32, Stop> {
        let found = self.stdio.streams.iter().find(|(known, _)| *known == value && value != 0);
        found.map(|(_, descriptor)| i32::from(*descriptor)).ok_or(Stop::Unmeasured(Case::Stream))
    }

    /// 記述子 `fd` へ `data` を書く。
    fn emit(&mut self, fd: i32, data: &[u8]) -> Result<(), Stop> {
        let outside = self.outside(fd)?;
        let writes = self.files.opened(fd)?.access.writes();
        match transfer::sink(outside, None, writes, false)? {
            Sink::Host(stream) => {
                self.pipe.send(stamp(self.host.wall()));
                self.host.write(stream, data).map_err(End::Host)?;
            }
            Sink::Here => self.files.write(fd, data)?,
            Sink::At(offset) => self.files.write_at(fd, data, offset)?,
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
        if self.stdio.made {
            return Ok(());
        }
        self.stdio.made = true;
        match self.outside(1) {
            Ok(Some(OUTPUT)) => Ok(()),
            Ok(_) => Err(Stop::Unmeasured(Case::Buffering)),
            Err(Stop::Errno(error)) if error == errno(Refusal::BadDescriptor) => self.set_errno(error),
            Err(other) => Err(other),
        }
    }

    /// `stream` (記述子) へ `data` を stdio で書く。標準出力は溜め、標準エラー出力はすぐに書く。
    fn print(&mut self, fd: i32, data: &[u8]) -> Result<(), Stop> {
        if fd != 1 {
            return self.emit(fd, data);
        }
        self.prepare()?;
        let out = self.stdio.held.push(data);
        if out.is_empty() { Ok(()) } else { self.emit(1, &out) }
    }

    /// 溜めた分を書く。書けなければ errno を残して `EOF`。
    fn flush(&mut self) -> Result<u64, Stop> {
        let held = self.stdio.held.take();
        if held.is_empty() {
            return Ok(0);
        }
        match self.emit(1, &held) {
            Ok(()) => Ok(0),
            Err(Stop::Errno(error)) => self.set_errno(error).map(|()| EOF),
            Err(other) => Err(other),
        }
    }

    /// 一度に渡すバイト列。溜める長さ以上は、macOS の書き方を確かめていない。
    fn given(data: Vec<u8>) -> Result<Vec<u8>, Stop> {
        if data.len() < BUFFER { Ok(data) } else { Err(Stop::Unmeasured(Case::Buffering)) }
    }

    /// 書式を読んで `fd` へ書き、書いた長さを返す。`registers` は可変長引数の整数の残りのレジスタ。
    fn formatted(&mut self, cpu: &Cpu, fd: i32, at: u64, registers: &'static [Reg]) -> Result<u64, Stop> {
        let text = Self::given(self.whole(at)?)?;
        // (呼んだ直後の RSP は戻り先で、その上がスタックの引数)
        let stack = cpu.reg(Reg::Rsp).wrapping_add(8);
        let mut arguments = Variadic { service: self, cpu, registers, vectors: 0, stack, long: false };
        let out = format::format(&text, &mut arguments).map_err(|refused| {
            Stop::Unmeasured(match refused {
                Unformatted::Argument => Case::Address,
                Unformatted::Directive | Unformatted::Long => Case::Format,
            })
        })?;
        if arguments.long {
            return Err(Stop::Unmeasured(Case::Buffering));
        }
        self.print(fd, &out)?;
        Ok(len64(out.len()))
    }

    fn stdio_function(&mut self, cpu: &Cpu, function: Function) -> Result<u64, Stop> {
        // (libSystem の関数は、四つめの引数を R10 に移して呼ぶ)
        let [first, second, third, fourth] = [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10].map(|reg| cpu.reg(reg));
        match function {
            Function::Printf => self.formatted(cpu, 1, first, &[Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9]),
            Function::Fprintf => {
                let fd = self.stream(first)?;
                self.formatted(cpu, fd, second, &[Reg::Rdx, Reg::R10, Reg::R8, Reg::R9])
            }
            Function::Puts => {
                let mut text = Self::given(self.whole(first)?)?;
                text.push(b'\n');
                self.print(1, &text)?;
                Ok(u64::from(b'\n'))
            }
            Function::Fputs => {
                let fd = self.stream(second)?;
                let text = Self::given(self.whole(first)?)?;
                self.print(fd, &text)?;
                Ok(len64(text.len()))
            }
            Function::Putchar => {
                let [byte, ..] = first.to_le_bytes();
                self.print(1, &[byte])?;
                Ok(u64::from(byte))
            }
            Function::Fwrite => {
                let fd = self.stream(fourth)?;
                let total = second.checked_mul(third).and_then(|total| usize::try_from(total).ok()).filter(|total| *total < BUFFER);
                let total = total.ok_or(Stop::Unmeasured(Case::Buffering))?;
                if total == 0 {
                    return Ok(0);
                }
                let data = self.take(first, total)?;
                if data.len() < total {
                    return Err(Stop::Unmeasured(Case::Address));
                }
                self.print(fd, &data)?;
                Ok(third)
            }
            Function::Fflush => {
                if first != 0 && self.stream(first)? != 1 {
                    return Ok(0);
                }
                self.flush()
            }
            // (終わる前の書き出し。失敗しても終わり方は変わらない)
            Function::Flush => self.flush().map(|_| u64::from(function.number())),
            Function::Smashed => {
                if self.stdio.held.is_empty() { Ok(u64::from(function.number())) } else { Err(Stop::Unmeasured(Case::Buffering)) }
            }
        }
    }
}
