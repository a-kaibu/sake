//! x64: 関数の表 (`.pdata`) の巻き戻し。

use sake_isa::Addr64;
use sake_num::{Absent, OrAbsent};
use sake_win64::context::{CONTEXT, load_registers, store_registers};
use sake_win64::unwind::{self, Failure, Function};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_x64::{Cpu, Reg};

use super::frame::StackFrame;
use super::source::{Entry, Images, Source, Stop};
use super::Walked;
use crate::addresses::runtime_function;
use crate::cases::ImagehlpCase;
use crate::image::Loaded;

/// 巻き戻しが読むプログラム。
struct Program<'s, 'c, 'g, I> {
    source: &'s mut Source<'c, 'g, I>,
    /// 今の関数の像の基底。
    base: u32,
}

impl<I: Images> unwind::Guest<Stop> for Program<'_, '_, '_, I> {
    fn load(&mut self, at: Addr64, out: &mut [u8]) -> Result<(), Stop> {
        let len = u32::try_from(out.len()).map_err(|_| Halt::Refused(ImagehlpCase::DamagedUnwindData.into()))?;
        match self.source.bytes(at.get(), len)? {
            Some(bytes) if bytes.len() == out.len() => {
                out.copy_from_slice(&bytes);
                Ok(())
            }
            Some(_) | None => Err(Stop::Unreadable),
        }
    }

    fn function(&mut self, rva: u32) -> Option<Function> {
        let image = Loaded::at(&mut self.source.guest, self.base).ok()?;
        let record = runtime_function(&mut self.source.guest, image, rva).ok()??;
        Some(Function::from_bytes(record))
    }
}

/// `pc` の関数の像の基底と項目。関数の表に無ければ `None` (葉)。
fn function<I: Images>(source: &mut Source<'_, '_, I>, pc: u64) -> Result<Option<(u32, Function)>, Stop> {
    let low = u32::try_from(pc).ok();
    match source.table(pc)? {
        Entry::Unrouted => {}
        Entry::Missing => return Ok(None),
        Entry::Found(record) => {
            // アプリの基底の関数が無ければ、読み込んだモジュールから引く。
            let routine = source.module(pc)?;
            let base = routine.or_else(|| low.and_then(|at| source.images.base_at(at))).absent(Absent::NotFound, 0);
            return Ok(Some((base, Function::from_bytes(record))));
        }
    }
    let Some(base) = low.and_then(|at| source.images.base_at(at)) else { return Ok(None) };
    let image = Loaded::at(&mut source.guest, base)?;
    let record = runtime_function(&mut source.guest, image, sake_num::low_word(pc).wrapping_sub(base))?;
    Ok(record.map(|record| (base, Function::from_bytes(record))))
}

/// `cpu` の呼び出し元。読めなければ `None`。
fn caller<I: Images>(source: &mut Source<'_, '_, I>, cpu: &Cpu) -> Result<Option<Cpu>, Stop> {
    let found = function(source, cpu.rip)?;
    // 葉はどの像の関数でもなく、基底を使わない。
    let base = found.map(|(base, _)| base).absent(Absent::NotFound, 0);
    let mut program = Program { source, base };
    let unwound = match found {
        Some((base, function)) => unwind::unwind(*cpu, u64::from(base), function, &mut program).map(|unwound| unwound.caller),
        None => unwind::leaf(*cpu, &mut program),
    };
    match unwound {
        Ok(caller) => Ok(Some(caller)),
        Err(Failure::Memory(Stop::Unreadable)) => Ok(None),
        Err(Failure::Memory(stop)) => Err(stop),
        Err(Failure::Malformed) => Err(Halt::Refused(ImagehlpCase::DamagedUnwindData.into()).into()),
    }
}

/// 一フレーム辿る。CONTEXT は今のフレームのレジスタを持つ。
pub(super) fn step<I: Images>(source: &mut Source<'_, '_, I>, before: &StackFrame, context: Va) -> Result<Walked, Stop> {
    if context.get() == 0 {
        return Err(Halt::Refused(ImagehlpCase::NoContext.into()).into());
    }
    let mut image = source.guest.read_vec(context, CONTEXT)?;
    let mut cpu = Cpu::new(0);
    load_registers(&mut cpu, &image);
    let mut written = None;
    if before.walked {
        if before.back == 0 {
            // 読めなかったフレームの後は、その失敗のまま。
            return Ok(Walked::end((before.frame == 0).then_some(WinError::PARTIAL_COPY)));
        }
        let Some(next) = caller(source, &cpu)? else { return Ok(Walked::end(Some(WinError::PARTIAL_COPY))) };
        cpu = next;
        store_registers(&mut image, &cpu);
        written = Some(image);
    } else if before.pc != cpu.rip {
        return Err(Halt::Refused(ImagehlpCase::ForeignContext.into()).into());
    }
    let mut frame = StackFrame { pc: cpu.rip, back: 0, frame: 0, stack: cpu.reg(Reg::Rsp), params: [0; 4], walked: true };
    let mut error = None;
    if let Some(above) = caller(source, &cpu)? {
        let home = above.reg(Reg::Rsp);
        frame.back = above.rip;
        // 引数は戻り先の番地の後ろ (呼び出し元の影の領域)。AddrFrame はその 16 バイト手前。
        frame.frame = home.wrapping_sub(16);
        for (param, at) in frame.params.iter_mut().zip((0_u64..).step_by(8)) {
            let word = source.bytes(home.wrapping_add(at), 8)?.map(|bytes| u64::from_le_bytes(sake_num::field(&bytes, 0)));
            *param = word.absent(Absent::Windows("x64stackframe"), 0);
        }
    } else {
        error = Some(WinError::PARTIAL_COPY);
    }
    Ok(Walked { moved: true, frame: Some(frame), context: written, error })
}
