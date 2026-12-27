//! x64 の例外と巻き戻しの口: RtlCaptureContext・RtlRestoreContext・RtlLookupFunctionEntry・RtlVirtualUnwind・
//! RtlPcToFileHeader・RaiseException と、ゲストの配送 (guest/crt/seh64.c) が呼ぶ口。
//!
//! どれも x64 だけの関数で、x64 の CPU の状態とイメージの関数の表 (.pdata) を直に扱うので、32 ビットの関数へは写さない。
//! 表は置いたイメージの頭から毎回引く (覚える状態を持たない)。巻き戻しの計算は [`sake_win64::unwind`]、CONTEXT の像は
//! [`sake_win64::context`] の純粋な関数。

use sake_kernel32_core::memory::regions::Wide;
use sake_kernel32_core::thread::frames::{Clear, Select};
use kome::{ProcessId, ThreadId};
use sake_isa::Addr64;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_mem::guest::host_len;
use sake_win64::context::{CONTEXT, PARAMETERS, Record, capture, decode, load_registers, store_registers};
use sake_win64::unwind::{self, Failure, Function, Handler};
use sake_x64::{Cpu, Reg};

use super::exception::named;
use super::gate::near;
use crate::end::{End, Exception, Unsupported};
use crate::guest::Va;
use crate::pe::{Functions, exception_table};
use crate::win::env::abi::{self, GuestError};
use crate::win::cases::Kernel32Case;
use crate::win::{Env, Windows, access_violation, state};

/// イメージの頭を読む長さ (置いたイメージの頭は最初のページにある)。
const HEADER: usize = 0x1000;
/// UNW_FLAG_EHANDLER。
const EHANDLER: u64 = 1;
/// UNW_FLAG_UHANDLER。
const UHANDLER: u64 = 2;
/// RtlRestoreContext が飛び越し (longjmp) の記録として扱う番号 (STATUS_LONGJUMP)。まとめた巻き戻しの記録は
/// ゲストの RtlRestoreContext (guest/crt/seh64.c) が扱う。
const LONG_JUMP: u32 = 0x8000_0026;
/// ソフトウェアの例外の番号で、Windows が落とすビット。
const RESERVED_CODE_BIT: u32 = 0x1000_0000;
/// EXCEPTION_NONCONTINUABLE。
const EXCEPTION_NONCONTINUABLE: u32 = 1;
/// x64 の RaiseException の記録に立つ印 (EXCEPTION_SOFTWARE_ORIGINATE、guest/x64seh.golden の flags)。
const EXCEPTION_SOFTWARE_ORIGINATE: u32 = 0x80;
/// 5 番目からの引数がある所の、戻り先の番地からの距離。
const STACK_ARGS: u64 = 40;

/// 巻き戻しの口の関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate::win) enum Primitive {
    #[save(1)]
    Capture,
    #[save(2)]
    Restore,
    #[save(3)]
    Lookup,
    #[save(4)]
    Unwind,
    #[save(5)]
    FileHeader,
    /// RaiseException。
    #[save(6)]
    Raise,
    /// 未処理の例外の関数 (guest/crt/seh64.c の口)。
    #[save(7)]
    TopFilter,
    /// 未処理の例外でプロセスを終える (guest/crt/seh64.c の口)。
    #[save(8)]
    Unhandled,
}

/// 口の関数の、DLL と名前。
const NAMES: [(&str, &str, Primitive); 8] = [
    ("kernel32", "RaiseException", Primitive::Raise),
    ("kernel32", "RtlCaptureContext", Primitive::Capture),
    ("kernel32", "RtlLookupFunctionEntry", Primitive::Lookup),
    ("kernel32", "RtlPcToFileHeader", Primitive::FileHeader),
        ("kernel32", "RtlVirtualUnwind", Primitive::Unwind),
    ("sake", "SakeRestoreContext", Primitive::Restore),
    ("sake", "SakeTopFilter", Primitive::TopFilter),
    ("sake", "SakeUnhandled", Primitive::Unhandled),
];

impl Primitive {
    /// DLL `module` (拡張子があってもよい) の `name` が口の関数なら、その口。ntdll の名前は kernel32 と同じ。
    ///
    /// # 契約
    /// - 後: 表にある DLL と名前の組だけ @test(sake::guests x64unwind::the_default_host_matches_windows)
    pub(super) fn find(module: &str, name: &str) -> Option<Primitive> {
        let module = module.to_ascii_lowercase();
        let module = module.strip_suffix(".dll").absent(Absent::NotFound, &module);
        let module = if module == "ntdll" { "kernel32" } else { module };
        NAMES.iter().find(|(owner, known, _)| *owner == module && *known == name).map(|&(_, _, primitive)| primitive)
    }
}

/// 口の仕事の後。
enum Next {
    /// この状態で続ける。
    Continue(Box<Cpu>),
    /// 例外を配る: 呼んだ所へ戻った状態と、記録。
    Raise(Box<(Cpu, Record)>),
    /// 例外を覚えてプロセスを終える。
    End(Exception),
}

/// 置いた x64 のイメージ一つと、その関数の表。
#[derive(Clone, Copy)]
struct Placed {
    base: u32,
    table: Functions,
}

/// ゲストのメモリを読み書きする手。
struct Memory<'a, 'e> {
    process: ProcessId,
    env: &'a mut Env<'e>,
    /// 口を呼んだ所 (4 GiB より上の番地を言うときに添える)。
    rip: u64,
}

impl Memory<'_, '_> {
    fn at(&self, addr: u64) -> Result<Va, GuestError> {
        Ok(Va::new(near(self.rip, addr)?))
    }

    fn read<const N: usize>(&mut self, addr: u64) -> Result<[u8; N], GuestError> {
        let at = self.at(addr)?;
        let mut out = [0; N];
        abi::read_into(self.process, self.env, at, &mut out)?;
        Ok(out)
    }

    fn word(&mut self, addr: u64) -> Result<u64, GuestError> {
        self.read(addr).map(u64::from_le_bytes)
    }

    fn write(&mut self, addr: u64, bytes: &[u8]) -> Result<(), GuestError> {
        let at = self.at(addr)?;
        abi::write_bytes(self.process, self.env, at, bytes)
    }

    fn context(&mut self, addr: u64) -> Result<Vec<u8>, GuestError> {
        let at = self.at(addr)?;
        abi::read_vec(self.process, self.env, at, CONTEXT)
    }

    /// 表の `index` 番目の項目。
    fn entry(&mut self, image: Placed, index: u32) -> Result<Option<Function>, GuestError> {
        let Some(rva) = image.table.entry(index) else { return Ok(None) };
        Ok(Some(Function::from_bytes(self.read(Wide { base: u64::from(image.base), offset: u64::from(rva) }.address())?)))
    }
}

/// 巻き戻しが読むプログラム。
struct Walk<'m, 'a, 'e> {
    memory: &'m mut Memory<'a, 'e>,
    image: Placed,
    /// 表の項目を読めなかった理由。
    failed: Option<GuestError>,
}

impl unwind::Guest<GuestError> for Walk<'_, '_, '_> {
    fn load(&mut self, at: Addr64, out: &mut [u8]) -> Result<(), GuestError> {
        let at = self.memory.at(at.get())?;
        abi::read_into(self.memory.process, self.memory.env, at, out)
    }

    fn function(&mut self, rva: u32) -> Option<Function> {
        let (memory, image) = (&mut *self.memory, self.image);
        match image.table.search(rva, |index| memory.entry(image, index)) {
            Ok(found) => found.map(|(_, function)| function),
            // 表を読めなければ、巻き戻しは壊れた情報として止まる。読めなかった理由は呼んだ側へ渡す。
            Err(failed) => {
                self.failed = Some(failed);
                None
            }
        }
    }
}

impl Windows {
    /// x64 のコードが巻き戻しの口 `primitive` を呼んだ。
    ///
    /// # 契約
    /// - 拒む: 扱わない使い方、4 GiB より上の番地、壊れた巻き戻しの情報、スレッドを続けられなければ `End`
    /// - 後: 口の仕事をして呼んだ所へ戻る (RtlRestoreContext は CONTEXT の所へ)。引数の指す所に触れられなければ access violation @test(sake::guests x64unwind::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self — 途中まで書いて止まる
    pub(super) fn call_primitive(&mut self, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu, primitive: Primitive) -> Result<(), End> {
        let rip = near(cpu.rip, cpu.rip)?;
        let done = self.run_primitive(env, cpu, primitive);
        match done {
            Ok(Next::Continue(next)) => {
                self.task_wide(thread)?.cpu = *next;
                env.kernel.continue_thread(thread)?;
                Ok(())
            }
            Ok(Next::Raise(raised)) => {
                let (next, record) = *raised;
                self.task_wide(thread)?.cpu = next;
                self.present_wide(env, thread, record.bytes(), named(&record))
            }
            Ok(Next::End(exception)) => self.end_wide(env, exception),
            Err(GuestError::Fault(fault)) => self.raise(env, thread, access_violation(rip, fault)),
            Err(GuestError::End(end)) => Err(end),
        }
    }

    /// 口の仕事をして、続ける状態を返す。
    fn run_primitive(&self, env: &mut Env<'_>, cpu: &Cpu, primitive: Primitive) -> Result<Next, GuestError> {
        let process = self.core.process;
        let mut memory = Memory { process, env, rip: cpu.rip };
        let [first, second, third, fourth] = [Reg::Rcx, Reg::Rdx, Reg::R8, Reg::R9].map(|reg| cpu.reg(reg));
        let rsp = cpu.reg(Reg::Rsp);
        let mut next = *cpu;
        next.rip = memory.word(rsp)?;
        next.set_reg(Reg::Rsp, rsp.wrapping_add(8));
        match primitive {
            Primitive::Capture => {
                let mut context = memory.context(first)?;
                capture(&mut context, &next);
                memory.write(first, &context)?;
            }
            Primitive::Restore => {
                if second != 0 && u32::from_le_bytes(memory.read(second)?) == LONG_JUMP {
                    return Err(refused("RtlRestoreContext", Kernel32Case::UnwindConsolidation));
                }
                let context = memory.context(first)?;
                let mut restored = *cpu;
                decode(&mut restored, &context);
                return Ok(Next::Continue(Box::new(restored)));
            }
            Primitive::Lookup => {
                let image = self.wide_image(&mut memory, first)?;
                let mut found = 0;
                // どのイメージの番地でもなければ、ImageBase は呼んだ側の値のまま (guest/x64unwind.golden の outside.base)。
                if let Some(image) = image {
                    memory.write(second, &u64::from(image.base).to_le_bytes())?;
                    let rva = u32::try_from(Wide { base: first, offset: u64::from(image.base) }.back()).map_err(|_| GuestError::End(state("イメージの外の番地")))?;
                    let searched = image.table.search(rva, |index| memory.entry(image, index))?;
                    if let Some(at) = searched.and_then(|(index, _)| image.table.entry(index)) {
                        found = Wide { base: u64::from(image.base), offset: u64::from(at) }.address();
                    }
                }
                next.set_reg(Reg::Rax, found);
            }
            Primitive::FileHeader => {
                let base = self.wide_image(&mut memory, first)?.map(|image| u64::from(image.base)).absent(Absent::NotFound, 0);
                memory.write(second, &base.to_le_bytes())?;
                next.set_reg(Reg::Rax, base);
            }
            Primitive::Unwind => {
                let mut stacked = [0u64; 4];
                for (offset, slot) in (0u64..).step_by(8).zip(&mut stacked) {
                    *slot = memory.word(Wide { base: Wide { base: rsp, offset: STACK_ARGS }.address(), offset }.address())?;
                }
                let [context_at, data_at, frame_at, pointers] = stacked;
                if pointers != 0 {
                    return Err(refused("RtlVirtualUnwind", Kernel32Case::ContextPointers));
                }
                let function = Function::from_bytes(memory.read(fourth)?);
                let image = self.wide_image(&mut memory, second)?.ok_or_else(|| refused("RtlVirtualUnwind", Kernel32Case::FunctionOutsideImage))?;
                let mut context = memory.context(context_at)?;
                let mut before = *cpu;
                load_registers(&mut before, &context);
                before.rip = third;
                let mut walk = Walk { memory: &mut memory, image, failed: None };
                let unwound = unwind::unwind(before, second, function, &mut walk);
                if let Some(failed) = walk.failed.take() {
                    return Err(failed);
                }
                let unwound = unwound.map_err(|failure| match failure {
                    Failure::Memory(error) => error,
                    Failure::Malformed => refused("RtlVirtualUnwind", Kernel32Case::MalformedUnwindInformation),
                })?;
                store_registers(&mut context, &unwound.caller);
                memory.write(context_at, &context)?;
                memory.write(frame_at, &unwound.frame.get().to_le_bytes())?;
                let wanted = |handler: &Handler| (first & EHANDLER != 0 && handler.exception) || (first & UHANDLER != 0 && handler.termination);
                let mut routine = 0;
                if let Some(handler) = unwound.handler.filter(wanted) {
                    memory.write(data_at, &Wide { base: second, offset: u64::from(handler.data) }.address().to_le_bytes())?;
                    routine = Wide { base: second, offset: u64::from(handler.routine) }.address();
                }
                next.set_reg(Reg::Rax, routine);
            }
            Primitive::Raise => {
                let mut information = [0u64; PARAMETERS];
                let mut count = 0;
                if fourth != 0 {
                    count = crate::win::ticks::return_words_64(third).0.min(15);
                    for (offset, slot) in (0u64..).step_by(8).zip(information.iter_mut()).take(host_len(count)) {
                        *slot = memory.word(Wide { base: fourth, offset }.address())?;
                    }
                }
                let (code, flags) = (Clear { flags: crate::win::ticks::return_words_64(first).0, mask: RESERVED_CODE_BIT }.apply(), Select { flags: crate::win::ticks::return_words_64(second).0, keep: EXCEPTION_NONCONTINUABLE, set: EXCEPTION_SOFTWARE_ORIGINATE }.apply());
                let record = Record { code, flags, address: cpu.rip, count, information };
                return Ok(Next::Raise(Box::new((next, record))));
            }
            Primitive::TopFilter => next.set_reg(Reg::Rax, u64::from(self.own.kernel32.top_filter)),
            Primitive::Unhandled => {
                let record = Record::read(&memory.read::<152>(first)?);
                return Ok(Next::End(named(&record)));
            }
        }
        Ok(Next::Continue(Box::new(next)))
    }

    /// `addr` を含む置いた x64 のイメージ。
    fn wide_image(&self, memory: &mut Memory<'_, '_>, addr: u64) -> Result<Option<Placed>, GuestError> {
        let Some(base) = u32::try_from(addr).ok().and_then(|addr| self.image_at(addr)) else { return Ok(None) };
        let header: [u8; HEADER] = memory.read(u64::from(base))?;
        Ok(exception_table(&header).map(|table| Placed { base, table }))
    }
}

/// 口 `api` の扱わない使い方。
fn refused(api: &'static str, case: Kernel32Case) -> GuestError {
    GuestError::End(End::Unsupported(Unsupported::Api { api, case: case.into() }))
}
