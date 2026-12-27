//! 可変長引数の読み方と、書式のある出力。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::format::{self, Arguments, Formatted, Unformatted};
use sake_mac_core::foundation::string;
use sake_mac_core::stdio::BUFFER;
use sake_mem::guest::len64;
use sake_process::input::Input;
use sake_x64::{Cpu, Reg, XmmReg};
use super::super::{Messaging, Service, Stop};
use crate::end::Case;
use super::Target;

/// 可変長引数の読み始め。
pub(super) struct Call<'s> {
    cpu: &'s Cpu,
    registers: &'static [Reg],
    objects: Option<&'s Messaging>,
}

/// 呼び出しの引数。整数はレジスタの残りの次にスタック、小数は XMM の次にスタック (System V)。
pub(super) struct Variadic<'c, 'a, 's, R, S, H, I> {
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
    /// 書式を読んだ結果。`registers` は可変長引数の整数の残りのレジスタ。
    pub(super) fn rendered(&mut self, cpu: &Cpu, at: u64, registers: &'static [Reg]) -> Result<Formatted, Stop> {
        let text = self.whole(at)?;
        // (溜める長さ以上の書式の、文字列でない所の分け方は確かめていない)
        if text.len() >= BUFFER {
            return Err(Stop::Unmeasured(Case::Buffering));
        }
        let call = Call { cpu, registers, objects: None };
        self.variadic(call, |arguments| format::format(&text, arguments))
    }

    /// `+[NSString stringWithFormat:]` の結果。可変長引数は R10・R8・R9 の次がスタック。
    pub(in crate::calls) fn format_string<'s>(&mut self, cpu: &'s Cpu, text: &[u8], messaging: &'s Messaging) -> Result<Vec<u8>, Stop> {
        let call = Call { cpu, registers: &[Reg::R10, Reg::R8, Reg::R9], objects: Some(messaging) };
        self.variadic(call, |arguments| format::foundation(text, arguments))
    }

    /// `call` の可変長引数を読み口にして `write` で書く。
    pub(super) fn variadic<'s, T>(&mut self, call: Call<'s>, write: impl for<'c, 'a> FnOnce(&mut Variadic<'c, 'a, 's, R, S, H, I>) -> Result<T, Unformatted>) -> Result<T, Stop> {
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
    pub(super) fn formatted(&mut self, cpu: &Cpu, target: Target, at: u64, registers: &'static [Reg]) -> Result<u64, Stop> {
        let out = self.rendered(cpu, at, registers)?;
        for piece in out.pieces() {
            self.print(target, piece)?;
        }
        Ok(len64(out.bytes.len()))
    }

    /// 書式を読んで `buffer` の `size` バイトに、0 で終わるように書く。返すのは切る前の長さ。
    pub(super) fn formatted_into(&mut self, cpu: &Cpu, buffer: u64, size: u64, at: u64, registers: &'static [Reg]) -> Result<u64, Stop> {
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
}
