//! 処理の関数から見たゲストのメモリ。


pub use kome::ProcessId;
pub use sake_isa::{Access, Cause, MemFault};
pub use sake_mem::guest::{Ptr, Va};
use sake_ordered::BTreeMap;

use crate::step::{Answer, Halt};

/// 文字列を読むとき最初に確保する単位の数。引数がこれに収まれば取り直しが起きない。
const TYPICAL_UNITS: usize = 64;

mod forward;
mod painting;
mod readable;
pub use forward::sole_process;
pub use painting::Painting;
#[cfg(test)]
mod tests;

/// プロセスごとのゲストのメモリ。
pub trait Memory {
    /// `at` から `into` の長さだけ読む。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    fn load(&mut self, process: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt>;

    /// `at` へ `bytes` を書く。触れられない所があれば、何も書かずに [`Halt::Fault`]。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    fn store(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt>;

    /// `at` から `len` バイトに書けるかを確かめる。内容は読まない。
    ///
    /// # Errors
    ///
    /// 書けなければ [`Halt::Fault`]。
    fn writable(&mut self, process: ProcessId, at: Va, len: usize) -> Result<(), Halt>;
}

/// [`Guest::read_vec`] の一度に読むバイトの数。
const CHUNK_LEN: u32 = 0x1_0000;
/// [`CHUNK_LEN`] の、並びの長さ。
const CHUNK: usize = 0x1_0000;

/// 呼んだプログラムのメモリ。読み書きは書いた順に起こり、触れられない番地で止まる。
pub struct Guest<'a> {
    memory: &'a mut dyn Memory,
    process: ProcessId,
}

impl<'a> Guest<'a> {
    /// プロセス `process` のメモリ。
    pub fn new(memory: &'a mut dyn Memory, process: ProcessId) -> Self {
        Self { memory, process }
    }

    /// プロセスを一つだけ持つメモリ。試験の模型が使う。
    pub fn sole(memory: &'a mut dyn Memory) -> Self {
        Self::new(memory, sole_process())
    }

    /// 同じメモリを短い間だけ貸す。
    pub fn reborrow(&mut self) -> Guest<'_> {
        Guest { memory: &mut *self.memory, process: self.process }
    }

    /// `at` から `N` バイトを読む。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn read<const N: usize>(&mut self, at: Va) -> Result<[u8; N], Halt> {
        let mut bytes = [0; N];
        self.memory.load(self.process, at, &mut bytes)?;
        Ok(bytes)
    }

    /// 番地 `at` から続く `N` 語。先頭の語から順に読む。
    ///
    /// # Errors
    /// 読めない番地がある。
    pub fn words<const N: usize>(&mut self, at: Va) -> Result<[u32; N], Halt> {
        let mut made = [0; N];
        let mut from = at;
        for word in &mut made {
            *word = u32::from_le_bytes(self.read(from)?);
            from = from.wrapping_add(4);
        }
        Ok(made)
    }

    /// `at` から `into` の長さだけ読む。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn read_into(&mut self, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        self.memory.load(self.process, at, into)
    }

    /// `at` から `len` バイトを読む。読めない番地で止まる前に、大きな入れ物を取らない。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn read_vec(&mut self, at: Va, len: usize) -> Result<Vec<u8>, Halt> {
        let mut bytes = Vec::new();
        let mut next = at.get();
        while bytes.len() < len {
            let mut chunk = vec![0; len.saturating_sub(bytes.len()).min(CHUNK)];
            self.read_into(Va::new(next), &mut chunk)?;
            bytes.extend(chunk);
            next = next.wrapping_add(CHUNK_LEN);
        }
        Ok(bytes)
    }

    /// `at` の 0 で終わるバイトの並びを、0 を含めずに読む。`limit` バイトまでに 0 が無ければ `None`。
    ///
    /// # Errors
    ///
    /// 0 までに触れられなければ [`Halt::Fault`]。
    pub fn c_string(&mut self, at: Va, limit: usize) -> Result<Option<Vec<u8>>, Halt> {
        self.terminated(at, limit)
    }

    /// `at` の 0 で終わる UTF-16 の単位の並びを、0 を含めずに読む。`limit` 単位までに 0 が無ければ `None`。
    ///
    /// # Errors
    ///
    /// 0 までに触れられなければ [`Halt::Fault`]。
    pub fn wide_string(&mut self, at: Va, limit: usize) -> Result<Option<Vec<u16>>, Halt> {
        self.terminated(at, limit)
    }

    /// 一つずつ読むので、0 の後ろのバイトには触れない。
    fn terminated<T: Unit>(&mut self, at: Va, limit: usize) -> Result<Option<Vec<T>>, Halt> {
        let mut units = Vec::with_capacity(limit.min(TYPICAL_UNITS));
        let mut next = at.get();
        while units.len() < limit {
            let unit = T::read(self, Va::new(next))?;
            if unit == T::default() {
                return Ok(Some(units));
            }
            units.push(unit);
            next = next.wrapping_add(T::SIZE);
        }
        Ok(None)
    }

    /// `at` へ `bytes` を書く。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.memory.store(self.process, at, bytes)
    }

    /// `at` へ語の列を小さい桁から書く。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn write_words(&mut self, at: Va, words: &[u32]) -> Result<(), Halt> {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        self.write(at, &bytes)
    }

    /// NULL でない `at` へ語の列を書く。NULL なら何もしない。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn write_optional_words(&mut self, at: Va, words: &[u32]) -> Result<(), Halt> {
        if at.get() == 0 {
            return Ok(());
        }
        self.write_words(at, words)
    }

    /// `at` へ語の列を書いて 0 (S_OK) を答える。
    ///
    /// # Errors
    ///
    /// 触れられなければ [`Halt::Fault`]。
    pub fn answer_words(&mut self, at: Va, words: &[u32]) -> Result<Answer, Halt> {
        self.write_words(at, words)?;
        Ok(Answer::new(0))
    }

    /// `at` から `len` バイトに書けるかを確かめる。内容は読まない。
    ///
    /// # Errors
    ///
    /// 書けなければ [`Halt::Fault`]。
    pub fn writable(&mut self, at: Va, len: usize) -> Result<(), Halt> {
        self.memory.writable(self.process, at, len)
    }

    /// `at` の 32 ビットを `change` で書き換え、前の値を返す。CPU の読んで書く一つの命令と同じく、
    /// 触れられなければ (読めないだけでも) 書く触れ方の失敗。
    ///
    /// # Errors
    ///
    /// 書けなければ [`Halt::Fault`]。
    pub fn modify(&mut self, at: Va, change: impl FnOnce(u32) -> u32) -> Result<u32, Halt> {
        self.memory.writable(self.process, at, 4)?;
        let old = u32::from_le_bytes(self.read(at)?);
        self.write(at, &change(old).to_le_bytes())?;
        Ok(old)
    }
}

/// 0 で終わる並びの一つ。
trait Unit: Copy + Default + PartialEq {
    /// バイトの数。
    const SIZE: u32;

    /// `at` の一つ。
    fn read(guest: &mut Guest<'_>, at: Va) -> Result<Self, Halt>;
}

impl Unit for u8 {
    const SIZE: u32 = 1;

    fn read(guest: &mut Guest<'_>, at: Va) -> Result<Self, Halt> {
        let [byte] = guest.read(at)?;
        Ok(byte)
    }
}

impl Unit for u16 {
    const SIZE: u32 = 2;

    fn read(guest: &mut Guest<'_>, at: Va) -> Result<Self, Halt> {
        guest.read(at).map(Self::from_le_bytes)
    }
}

/// 触れられなかったことを、例外でなく関数の答えにするための分け方。
pub trait OrFault<T> {
    /// 触れられなければ、触れられなかった番地と触れ方を内側の `Err` にする。
    ///
    /// # Errors
    ///
    /// 触れられないことの外の止まり方。
    fn or_fault(self) -> Result<Result<T, MemFault>, Halt>;
}

impl<T> OrFault<T> for Result<T, Halt> {
    fn or_fault(self) -> Result<Result<T, MemFault>, Halt> {
        match self {
            Ok(value) => Ok(Ok(value)),
            Err(Halt::Fault(fault)) => Ok(Err(fault)),
            Err(halt @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => Err(halt),
        }
    }
}

/// 番地からバイトへの表。無い番地は触れられない。
impl Memory for BTreeMap<u32, u8> {
    fn load(&mut self, _: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        for (byte, addr) in into.iter_mut().zip(at.get()..) {
            *byte = *self.get(&addr).ok_or(missing(addr, Access::Read))?;
        }
        Ok(())
    }

    fn store(&mut self, _: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        present(self, at, bytes.len())?;
        for (byte, addr) in bytes.iter().zip(at.get()..) {
            *self.get_mut(&addr).ok_or(missing(addr, Access::Write))? = *byte;
        }
        Ok(())
    }

    fn writable(&mut self, _: ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        present(self, at, len)
    }
}

/// `at` からの `len` バイトが全てあるか。無ければ最初の無い番地の書く失敗。
fn present(memory: &BTreeMap<u32, u8>, at: Va, len: usize) -> Result<(), Halt> {
    match (at.get()..).take(len).find(|addr| !memory.contains_key(addr)) {
        Some(addr) => Err(missing(addr, Access::Write)),
        None => Ok(()),
    }
}

/// ページの無い番地 `addr` に触れた。
const fn missing(addr: u32, access: Access) -> Halt {
    Halt::Fault(MemFault { addr, access, cause: Cause::NotPresent })
}
