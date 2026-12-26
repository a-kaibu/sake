//! x64 のスタックの巻き戻しの口: RtlCaptureContext・RtlRestoreContext・RtlLookupFunctionEntry・RtlVirtualUnwind・
//! RtlPcToFileHeader。
//!
//! どれも x64 だけの関数で、x64 の CPU の状態とイメージの関数の表 (.pdata) を直に扱うので、32 ビットの関数へは写さない。
//! 表は置いたイメージの頭から毎回引く (覚える状態を持たない)。巻き戻しの計算は [`sake_win64::unwind`]、CONTEXT の像は
//! [`sake_win64::context`] の純粋な関数。

use kome::{ProcessId, ThreadId};
use sake_isa::Addr64;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_win64::context::{CONTEXT, capture, decode, load_registers, store_registers};
use sake_win64::unwind::{self, Failure, Function, Handler};
use sake_x64::{Cpu, Reg};

use super::gate::near;
use crate::end::{End, Unsupported};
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
/// RtlRestoreContext が例外の記録を見て別の動きをする番号 (STATUS_UNWIND_CONSOLIDATE と STATUS_LONGJUMP)。
const RESTORING_CODES: [u32; 2] = [0x8000_0029, 0x8000_0026];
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
}

/// 口の関数の名前。
const NAMES: [(&str, Primitive); 5] = [
    ("RtlCaptureContext", Primitive::Capture),
    ("RtlLookupFunctionEntry", Primitive::Lookup),
    ("RtlPcToFileHeader", Primitive::FileHeader),
    ("RtlRestoreContext", Primitive::Restore),
    ("RtlVirtualUnwind", Primitive::Unwind),
];

impl Primitive {
    /// DLL `module` (拡張子があってもよい) の `name` が巻き戻しの口なら、その関数。
    ///
    /// # 契約
    /// - 後: kernel32 か ntdll の、表にある名前だけ @test(sake::guests x64unwind::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどれでも (表と比べるだけ)
    pub(super) fn find(module: &str, name: &str) -> Option<Primitive> {
        let module = module.to_ascii_lowercase();
        let module = module.strip_suffix(".dll").absent(Absent::NotFound, &module);
        (module == "kernel32" || module == "ntdll").then(|| NAMES.iter().find(|(known, _)| *known == name).map(|&(_, primitive)| primitive)).flatten()
    }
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
        Ok(Some(Function::from_bytes(self.read(u64::from(image.base).wrapping_add(u64::from(rva)))?)))
    }
}

/// 巻き戻しが読むプログラム。
struct Walk<'m, 'a, 'e> {
    memory: &'m mut Memory<'a, 'e>,
    image: Placed,
}

impl unwind::Guest<GuestError> for Walk<'_, '_, '_> {
    fn load(&mut self, at: Addr64, out: &mut [u8]) -> Result<(), GuestError> {
        let at = self.memory.at(at.get())?;
        abi::read_into(self.memory.process, self.memory.env, at, out)
    }

    fn function(&mut self, rva: u32) -> Option<Function> {
        let (memory, image) = (&mut *self.memory, self.image);
        image.table.search(rva, |index| memory.entry(image, index)).ok().flatten().map(|(_, function)| function)
    }
}

impl Windows {
    /// x64 のコードが巻き戻しの口 `primitive` を呼んだ。
    ///
    /// # 契約
    /// - 拒む: 扱わない使い方、4 GiB より上の番地、壊れた巻き戻しの情報、スレッドを続けられなければ `End`
    /// - 後: 口の仕事をして呼んだ所へ戻る (RtlRestoreContext は CONTEXT の所へ)。引数の指す所に触れられなければ access violation @test(sake::guests x64unwind::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 途中まで書いて止まる
    ///
    /// 篩型で絞らない: 値はどれでも (触れられなければ例外にする)
    pub(super) fn call_primitive(&mut self, env: &mut Env<'_>, thread: ThreadId, cpu: &Cpu, primitive: Primitive) -> Result<(), End> {
        let rip = near(cpu.rip, cpu.rip)?;
        let done = self.run_primitive(env, cpu, primitive);
        let next = match done {
            Ok(next) => next,
            Err(GuestError::Fault(fault)) => return self.raise(env, thread, access_violation(rip, fault)),
            Err(GuestError::End(end)) => return Err(end),
        };
        self.task_wide(thread)?.cpu = next;
        env.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// 口の仕事をして、続ける状態を返す。
    fn run_primitive(&self, env: &mut Env<'_>, cpu: &Cpu, primitive: Primitive) -> Result<Cpu, GuestError> {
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
                if second != 0 && RESTORING_CODES.contains(&u32::from_le_bytes(memory.read(second)?)) {
                    return Err(refused("RtlRestoreContext", Kernel32Case::UnwindConsolidation));
                }
                let context = memory.context(first)?;
                let mut restored = *cpu;
                decode(&mut restored, &context);
                return Ok(restored);
            }
            Primitive::Lookup => {
                let image = self.wide_image(&mut memory, first)?;
                let mut found = 0;
                // どのイメージの番地でもなければ、ImageBase は呼んだ側の値のまま (guest/x64unwind.golden の outside.base)。
                if let Some(image) = image {
                    memory.write(second, &u64::from(image.base).to_le_bytes())?;
                    let rva = u32::try_from(first.wrapping_sub(u64::from(image.base))).map_err(|_| GuestError::End(state("イメージの外の番地")))?;
                    let searched = image.table.search(rva, |index| memory.entry(image, index))?;
                    if let Some(at) = searched.and_then(|(index, _)| image.table.entry(index)) {
                        found = u64::from(image.base).wrapping_add(u64::from(at));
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
                    *slot = memory.word(rsp.wrapping_add(STACK_ARGS).wrapping_add(offset))?;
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
                let unwound = unwind::unwind(before, second, function, &mut Walk { memory: &mut memory, image }).map_err(|failure| match failure {
                    Failure::Memory(error) => error,
                    Failure::Malformed => refused("RtlVirtualUnwind", Kernel32Case::MalformedUnwindInformation),
                })?;
                store_registers(&mut context, &unwound.caller);
                memory.write(context_at, &context)?;
                memory.write(frame_at, &unwound.frame.get().to_le_bytes())?;
                let wanted = |handler: &Handler| (first & EHANDLER != 0 && handler.exception) || (first & UHANDLER != 0 && handler.termination);
                let mut routine = 0;
                if let Some(handler) = unwound.handler.filter(wanted) {
                    memory.write(data_at, &second.wrapping_add(u64::from(handler.data)).to_le_bytes())?;
                    routine = second.wrapping_add(u64::from(handler.routine));
                }
                next.set_reg(Reg::Rax, routine);
            }
        }
        Ok(next)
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
