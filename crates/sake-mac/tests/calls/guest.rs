//! 試験の客: page zero だけの番地と、分かれて届く標準入力と、呼び出しを行う口。

use std::collections::VecDeque;

use kome::{AddrWidth, InstanceId, Kernel, Limits, ProcessId};
use sake_core::host::StorageError;
use sake_cpu::Flags;
use sake_files::Files;
use sake_files::store::InMemory;
use sake_guestmem::region::VecRegion;
use sake_host_fake::{Behavior, FakeHost};
use sake_mac::calls::{Libc, Pending, Service, StandardPipe};
use sake_mac::end::End;
use sake_mac::input::{Arrival, Input, Span};
use sake_mac::mman::{Layout, ProcessMemory};
use sake_process::space::Spaces;
use sake_x64::{Cpu, Reg};

use crate::common::files;

/// 端末の設定を聞く ioctl の命令。
pub(crate) const TIOCGETA: u64 = 0x4048_7413;

pub(crate) const DATA: u64 = 0x1_0000_0000;
pub(crate) const SIZE: u64 = 0x1_0000;
/// 読む場所の始まり。
pub(crate) const OUT: u64 = DATA + 0x8000;

/// 記録したメモリの操作の番地 0。
pub(crate) const REGION: u64 = 0x5000_0000_0000;

/// page zero だけの番地。
pub(crate) struct Empty {
    spaces: Spaces<VecRegion>,
    process: ProcessId,
    layout: Layout,
}

impl Empty {
    pub(crate) fn new(limits: Limits) -> Empty {
        let (spaces, process) = Spaces::alone(Kernel::new(InstanceId::new(1), limits).unwrap().0, VecRegion::default(), AddrWidth::Bits64).unwrap();
        Empty { spaces, process, layout: Layout::new(1 << 32) }
    }

    pub(crate) fn view(&mut self) -> ProcessMemory<'_, VecRegion> {
        ProcessMemory { space: self.spaces.of(self.process), layout: &mut self.layout }
    }
}

/// 分かれて届く標準入力。次の分は、前の分を読み切って読もうとしたときに届く。
pub(crate) struct Parts {
    now: &'static [u8],
    later: VecDeque<&'static [u8]>,
}

impl Parts {
    pub(crate) fn new(parts: &[&'static [u8]]) -> Parts {
        let mut later: VecDeque<_> = parts.iter().copied().collect();
        Parts { now: later.pop_front().unwrap_or_default(), later }
    }

    /// 書く側が `part` を送る。最初の分は、すぐに届いている。
    pub(crate) fn feed(&mut self, part: &'static [u8]) {
        if self.now.is_empty() && self.later.is_empty() {
            self.now = part;
        } else {
            self.later.push_back(part);
        }
    }
}

impl Input for Parts {
    fn arrived(&mut self) -> Result<&[u8], StorageError> {
        if self.now.is_empty() {
            self.now = self.later.pop_front().unwrap_or_default();
        }
        Ok(self.now)
    }

    fn wait(&mut self, limit: Option<Span>) -> Result<Arrival, StorageError> {
        // (限りなく待てば、次の分が届く)
        if limit.is_none() && self.now.is_empty() {
            self.now = self.later.pop_front().unwrap_or_default();
        }
        Ok(match (self.now.is_empty(), self.later.is_empty()) {
            (false, _) => Arrival::Bytes,
            (true, true) => Arrival::Ended,
            (true, false) => Arrival::Nothing,
        })
    }

    fn closed(&mut self) -> Result<bool, StorageError> {
        Ok(self.later.is_empty())
    }

    fn consume(&mut self, count: usize) {
        self.now = self.now.get(count..).unwrap_or_default();
    }

    fn random(&mut self, _out: &mut [u8]) -> Result<(), StorageError> {
        Err(StorageError::Failed)
    }
}

pub(crate) struct Guest {
    pub(crate) memory: Empty,
    pub(crate) files: Files<InMemory>,
    pub(crate) host: FakeHost,
    pub(crate) input: Parts,
    pub(crate) pipe: StandardPipe,
    pub(crate) libc: Libc,
    pub(crate) pending: Pending,
}

impl Guest {
        pub(crate) fn new() -> Guest {
            let mut guest = Guest { memory: Empty::new(Limits::DEFAULT), files: files(), host: FakeHost::new(Behavior::default()), input: Parts::new(&[b"abcdef"]), pipe: StandardPipe::default(), libc: Libc::default(), pending: Pending::default() };
            assert_eq!(guest.call(197, &[DATA, SIZE, 3, 0x1012, u64::MAX, 0]), Ok(Ok((DATA, 0))));
            guest
        }

        pub(crate) fn put(&mut self, at: u64, data: &[u8]) {
            assert_eq!(self.memory.view().copy_out(&mut self.files, at, data), Ok(data.len()));
        }

        pub(crate) fn get(&mut self, at: u64, size: usize) -> Vec<u8> {
            let mut out = vec![0; size];
            assert_eq!(self.memory.view().copy_in(&mut self.files, at, &mut out), Ok(size));
            out
        }

        pub(crate) fn once(&mut self, cpu: &mut Cpu) -> Result<sake_mac::calls::Outcome, End> {
            Service { memory: self.memory.view(), files: &mut self.files, host: &mut self.host, input: &mut self.input, pipe: &mut self.pipe, libc: &mut self.libc, pending: &mut self.pending, signals: &mut sake_mac::calls::Signals::default() }.call(cpu)
        }

        pub(crate) fn call(&mut self, number: u32, arguments: &[u64]) -> Result<Result<(u64, u64), u64>, End> {
            let mut cpu = Cpu::new(0x1000);
            // (引数の無いレジスタは、RDX が変わらないことを見るための値)
            cpu.set_reg(Reg::Rdx, 0x5555);
            start(&mut cpu, number, arguments);
            // (実行の統括と同じく、待てと言われれば待って同じ呼び出しを行う)
            loop {
                match self.once(&mut cpu)? {
                    sake_mac::calls::Outcome::Wait => {
                        self.input.wait(None).unwrap();
                    }
                    outcome @ (sake_mac::calls::Outcome::Continue | sake_mac::calls::Outcome::Exit(_) | sake_mac::calls::Outcome::Sigreturn | sake_mac::calls::Outcome::Spawn(_) | sake_mac::calls::Outcome::Blocked | sake_mac::calls::Outcome::Sleeping(_) | sake_mac::calls::Outcome::Over | sake_mac::calls::Outcome::Yield | sake_mac::calls::Outcome::Launch | sake_mac::calls::Outcome::Fork) => {
                        assert_eq!(outcome, sake_mac::calls::Outcome::Continue);
                        break;
                    }
                }
            }
            let (first, second) = (cpu.reg(Reg::Rax), cpu.reg(Reg::Rdx));
            Ok(if cpu.flags.any(Flags::CF) { Err(first) } else { Ok((first, second)) })
        }

        /// ファイル `name` (一文字) を作り、"hello" を書いた客。記述子は 3。"hello" は `DATA + 0x100` にも残る。
        pub(crate) fn with_hello(name: u8, mode: u64) -> Guest {
            let mut guest = Guest::new();
            guest.put(DATA, &[name, 0]);
            guest.put(DATA + 0x100, b"hello");
            assert_eq!(guest.call(5, &[DATA, 0x202, mode]), Ok(Ok((3, 0))));
            assert_eq!(guest.call(4, &[3, DATA + 0x100, 5]), Ok(Ok((5, 0))));
            guest
        }

        /// 数を一つ答える呼び出し。
        pub(crate) fn plain(&mut self, number: u32, arguments: &[u64]) -> Result<Result<String, u64>, End> {
            self.call(number, arguments).map(|answer| answer.map(|(first, _)| first.to_string()))
        }
}

/// `cpu` のレジスタを、`number` の呼び出しを始める形にする。
pub(crate) fn start(cpu: &mut Cpu, number: u32, arguments: &[u64]) {
    cpu.set_reg(Reg::Rax, u64::from((2_u32 << 24).checked_add(number).unwrap()));
    for (reg, value) in [Reg::Rdi, Reg::Rsi, Reg::Rdx, Reg::R10, Reg::R8, Reg::R9].into_iter().zip(arguments) {
        cpu.set_reg(reg, *value);
    }
}

/// `number` の呼び出しを始めた CPU。
pub(crate) fn calling(number: u32, arguments: &[u64]) -> Cpu {
    let mut cpu = Cpu::new(0x1000);
    start(&mut cpu, number, arguments);
    cpu
}

/// 8 バイトの数を読む。
pub(crate) fn long(data: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(data.get(at..).unwrap().first_chunk().copied().unwrap())
}
