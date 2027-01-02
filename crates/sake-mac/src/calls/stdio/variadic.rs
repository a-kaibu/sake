//! 可変長引数の読み方と、書式のある出力。

use sake_core::host::{Clock, Console};
use sake_files::Refusal;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::format::{self, Arguments, Formatted, Unformatted};
use sake_mac_core::foundation::string;
use sake_mac_core::stdio::BUFFER;
use sake_mac_core::va::VaList;
use sake_mem::guest::len64;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg, XmmReg};
use super::super::{Messaging, Service, Stop, errno};
use crate::end::Case;
use super::Target;

/// `syslog` の `priority` の、重さ (下の 3 ビット) と種類 (その上の 7 ビット)。
const PRIORITIES: u64 = 0x3FF;

/// 可変長引数の読み始め。
pub(super) struct Call<'s> {
    source: Source<'s>,
    objects: Option<&'s Messaging>,
}

/// 引数の置かれている所。
enum Source<'s> {
    /// 呼び出しの引数。整数はレジスタの残りの次にスタック、小数は XMM の次にスタック (System V)。
    Frame { cpu: &'s Cpu, registers: &'static [Reg], vectors: usize, stack: u64 },
    /// ゲストの `va_list` の指す所。
    List(&'s mut VaList),
}

/// 次の引数。
enum Place {
    /// レジスタの値。
    Value(u64),
    /// ゲストのメモリの番地。
    Memory(u64),
}

impl<'s> Call<'s> {
    /// 呼んだ直後の `cpu` の引数。`registers` は可変長引数の整数の残りのレジスタ。
    const fn frame(cpu: &'s Cpu, registers: &'static [Reg], objects: Option<&'s Messaging>) -> Call<'s> {
        // (呼んだ直後の RSP は戻り先で、その上がスタックの引数)
        let stack = cpu.reg(Reg::Rsp).wrapping_add(8);
        Call { source: Source::Frame { cpu, registers, vectors: 0, stack }, objects }
    }
}

impl Source<'_> {
    fn integer(&mut self) -> Place {
        match self {
            Source::Frame { cpu, registers, stack, .. } => match registers.split_first() {
                Some((first, rest)) => {
                    *registers = rest;
                    Place::Value(cpu.reg(*first))
                }
                None => stacked(stack),
            },
            Source::List(list) => Place::Memory(list.integer()),
        }
    }

    fn double(&mut self) -> Place {
        match self {
            Source::Frame { cpu, vectors, stack, .. } => {
                // (引数の XMM は八つ)
                match XmmReg::ALL.get(..8).and_then(|registers| registers.get(*vectors)) {
                    Some(register) => {
                        *vectors = vectors.saturating_add(1);
                        let [a, b, c, d, e, f, g, h, ..] = cpu.xmm(*register).to_le_bytes();
                        Place::Value(u64::from_le_bytes([a, b, c, d, e, f, g, h]))
                    }
                    None => stacked(stack),
                }
            }
            Source::List(list) => Place::Memory(list.double()),
        }
    }
}

/// スタックの次の一つ。
const fn stacked(stack: &mut u64) -> Place {
    let at = *stack;
    *stack = stack.wrapping_add(8);
    Place::Memory(at)
}

/// 呼び出しの引数を順に読む口。
pub(super) struct Variadic<'c, 'a, 's, R, S, H, I> {
    service: &'c mut Service<'a, R, S, H, I>,
    source: Source<'s>,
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

    fn at(&mut self, place: Place) -> Option<u64> {
        match place {
            Place::Value(value) => Some(value),
            Place::Memory(at) => {
                let mut word = [0; 8];
                let read = self.service.memory.copy_in(self.service.files, at, &mut word);
                let read = self.kept(read.map_err(Stop::from))?;
                (read == word.len()).then(|| u64::from_le_bytes(word))
            }
        }
    }
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Arguments for Variadic<'_, '_, '_, R, S, H, I> {
    fn integer(&mut self) -> Option<u64> {
        let place = self.source.integer();
        self.at(place)
    }

    fn double(&mut self) -> Option<u64> {
        let place = self.source.double();
        self.at(place)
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
    /// `at` の書式を `call` の引数で読んだ結果。
    fn rendered(&mut self, call: Call<'_>, at: u64) -> Result<Formatted, Stop> {
        let text = self.whole(at)?;
        // (溜める長さ以上の書式の、文字列でない所の分け方は確かめていない)
        if text.len() >= BUFFER {
            return Err(Stop::Unmeasured(Case::Buffering));
        }
        self.variadic(call, |arguments| format::format(&text, arguments))
    }

    /// `+[NSString stringWithFormat:]` の結果。可変長引数は R10・R8・R9 の次がスタック。
    pub(in crate::calls) fn format_string<'s>(&mut self, cpu: &'s Cpu, text: &[u8], messaging: &'s Messaging) -> Result<Vec<u8>, Stop> {
        self.variadic(Call::frame(cpu, &[Reg::R10, Reg::R8, Reg::R9], Some(messaging)), |arguments| format::foundation(text, arguments))
    }

    /// `NSLog` の書式を読んだ結果。可変長引数は RSI・RDX・R10・R8・R9 の次がスタック。
    pub(in crate::calls) fn format_logged<'s>(&mut self, cpu: &'s Cpu, text: &[u8], messaging: &'s Messaging) -> Result<Vec<u8>, Stop> {
        self.variadic(Call::frame(cpu, &[Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9], Some(messaging)), |arguments| format::foundation(text, arguments))
    }

    /// `call` の可変長引数を読み口にして `write` で書く。
    fn variadic<'s, T>(&mut self, call: Call<'s>, write: impl for<'c, 'a> FnOnce(&mut Variadic<'c, 'a, 's, R, S, H, I>) -> Result<T, Unformatted>) -> Result<T, Stop> {
        let Call { source, objects } = call;
        let mut arguments = Variadic { service: self, source, objects, failed: None };
        let written = write(&mut arguments);
        written.map_err(|refused| match (arguments.failed, refused) {
            (Some(stop), _) => stop,
            (None, Unformatted::Argument) => Stop::Unmeasured(Case::Address),
            (None, Unformatted::Directive | Unformatted::Long) => Stop::Unmeasured(Case::Format),
        })
    }

    /// `syslog(priority, format, ...)`: `openlog` の無いプロセスの記録は、記述子のどれにも出ない。書式は引数を読んで
    /// 当てる。プロセスの初めの呼び出しは errno を EINVAL にし、後の呼び出しは変えない (kikizake の組 `dynamic`)。
    pub(super) fn logged(&mut self, cpu: &Cpu, priority: u64, at: u64) -> Result<u64, Stop> {
        // (重さと種類のビットの外がある形は確かめていない。`priority` は `int`)
        if priority & u64::from(u32::MAX) > PRIORITIES {
            return Err(Stop::Unmeasured(Case::Format));
        }
        let text = format::without_errno(&self.whole(at)?);
        self.variadic(Call::frame(cpu, &[Reg::Rdx, Reg::R10, Reg::R8, Reg::R9], None), |arguments| format::format(&text, arguments))?;
        if !self.libc.logged {
            self.libc.logged = true;
            self.set_errno(errno(Refusal::Invalid))?;
        }
        Ok(0)
    }

    /// 書式を読んで `target` へ書き、書いた長さを返す。
    pub(super) fn formatted(&mut self, cpu: &Cpu, target: Target, at: u64, registers: &'static [Reg]) -> Result<u64, Stop> {
        let out = self.rendered(Call::frame(cpu, registers, None), at)?;
        for piece in out.pieces() {
            self.print(target, piece)?;
        }
        Ok(len64(out.bytes.len()))
    }

    /// 書式を読んで `buffer` の `size` バイトに、0 で終わるように書く。返すのは切る前の長さ。
    pub(super) fn formatted_into(&mut self, cpu: &Cpu, buffer: u64, size: u64, at: u64, registers: &'static [Reg]) -> Result<u64, Stop> {
        let out = self.rendered(Call::frame(cpu, registers, None), at)?;
        self.cut_into(buffer, size, out)
    }

    /// `asprintf(result, format, ...)`: 書いた文字列の塊を確保して `result` に置く。
    pub(super) fn allocated_format(&mut self, cpu: &Cpu, result: u64, at: u64) -> Result<u64, Stop> {
        let out = self.rendered(Call::frame(cpu, &[Reg::Rdx, Reg::R10, Reg::R8, Reg::R9], None), at)?;
        let length = len64(out.bytes.len());
        let block = self.allocate(length.saturating_add(1))?;
        if block == 0 {
            return Err(Stop::Unmeasured(Case::Heap));
        }
        self.cut_into(block, length.saturating_add(1), out)?;
        self.store(result, &block.to_le_bytes())?;
        Ok(length)
    }

    /// `vsnprintf`: 引数はゲストの `va_list` から読み、読んだ分だけ `va_list` を進める。
    pub(super) fn listed_into(&mut self, buffer: u64, size: u64, at: u64, list: u64) -> Result<u64, Stop> {
        let held = self.take(list, 24)?;
        let held = <[u8; 24]>::try_from(held).map_err(|_| Stop::Unmeasured(Case::Address))?;
        let mut arguments = VaList::read(held);
        let out = self.rendered(Call { source: Source::List(&mut arguments), objects: None }, at)?;
        self.store(list, &arguments.bytes())?;
        self.cut_into(buffer, size, out)
    }

    fn cut_into(&mut self, buffer: u64, size: u64, out: Formatted) -> Result<u64, Stop> {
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
}
