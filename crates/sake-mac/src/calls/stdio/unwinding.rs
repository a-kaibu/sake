//! `_Unwind_*`: 表を読んで枠をたどり、personality・後始末・`_Unwind_Backtrace` の関数をゲストで呼び、着地の枠へ移る。

use std::rc::Rc;

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_unwind::{CONTEXT, Context, Next, Personality, Phase, Registers, Stepped, reason};
use sake_num::{Absent, OrAbsent as _};
use sake_process::input::Input;
use sake_x64::{Cpu, Reg};

use super::Done;
use super::images::Image;
use crate::calls::{Service, Stop};
use crate::end::Case;

/// DWARF の番号の順のレジスタ。
pub(in crate::calls) const ORDER: [Reg; 16] = [
    Reg::Rax, Reg::Rdx, Reg::Rcx, Reg::Rbx, Reg::Rsi, Reg::Rdi, Reg::Rbp, Reg::Rsp,
    Reg::R8, Reg::R9, Reg::R10, Reg::R11, Reg::R12, Reg::R13, Reg::R14, Reg::R15,
];
/// 呼び出しの形の控えの版。
const VERSION: u64 = 1;
/// `_URC_FOREIGN_EXCEPTION_CAUGHT`。
const FOREIGN_CAUGHT: u64 = 1;
/// `_Unwind_Exception` の、後始末の関数と二つの作業の語の位置。
const CLEANUP: u64 = 8;
const PRIVATE_1: u64 = 16;
const PRIVATE_2: u64 = 24;
/// rsp の控えの上の、積んだ RBX と戻り先。
const SAVED: u64 = 8;

/// 途中の呼び出し。
#[derive(Debug)]
pub(super) struct Unwinding {
    kind: Kind,
    /// 呼んだ側のレジスタ (ここからたどる)。
    origin: Registers,
    /// 今の枠のレジスタ。
    registers: Registers,
    /// 今の枠の呼んだ側。表に無い枠は `None`。
    stepped: Option<Stepped>,
    /// 枠の控えを置く番地。
    context: u64,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    /// 例外を運ぶ。`returns` は呼んだ所へ戻れる (`_Unwind_Resume` は戻れない)。
    Raise { exception: u64, phase: Phase, returns: bool },
    Backtrace { callback: u64, argument: u64 },
    Delete,
}

/// `origin` の呼び出しが `code` を返して戻る。
fn returned(mut origin: Registers, code: u64) -> Done {
    let [rax, ..] = &mut origin.general;
    *rax = code;
    Done::Enter(Box::new(origin))
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `_Unwind_RaiseException(exception)`。
    pub(super) fn unwind_raise(&mut self, cpu: &Cpu, exception: u64) -> Result<Done, Stop> {
        self.put_word(exception.wrapping_add(PRIVATE_1), 0)?;
        self.unwind_start(cpu, Kind::Raise { exception, phase: Phase::Search, returns: true })
    }

    /// `_Unwind_Resume(exception)`: 捕まえる枠は投げた時に控えてある。
    pub(super) fn unwind_resume(&mut self, cpu: &Cpu, exception: u64) -> Result<Done, Stop> {
        let handler = self.word(exception.wrapping_add(PRIVATE_2))?;
        self.unwind_start(cpu, Kind::Raise { exception, phase: Phase::Cleanup { handler }, returns: false })
    }

    /// `_Unwind_Backtrace(callback, argument)`。
    pub(super) fn unwind_backtrace(&mut self, cpu: &Cpu, callback: u64, argument: u64) -> Result<Done, Stop> {
        self.unwind_start(cpu, Kind::Backtrace { callback, argument })
    }

    /// `_Unwind_DeleteException(exception)`: 後始末の関数があれば呼ぶ。
    pub(super) fn unwind_delete(&mut self, cpu: &Cpu, exception: u64) -> Result<Done, Stop> {
        let cleanup = self.word(exception.wrapping_add(CLEANUP))?;
        let unwinding = self.started(cpu, Kind::Delete)?;
        if cleanup == 0 {
            return Ok(Done::Enter(Box::new(unwinding.origin)));
        }
        self.libc.local.unwinds.push(unwinding);
        Ok(Done::Call { at: cleanup, args: [FOREIGN_CAUGHT, exception, 0, 0, 0] })
    }

    /// `_Unwind_GetGR(context, index)`。
    pub(super) fn unwind_register(&mut self, context: u64, index: u64) -> Result<u64, Stop> {
        let context = self.context(context)?;
        let register = usize::try_from(index).ok().and_then(|at| context.registers.general.get(at).copied());
        register.ok_or(Stop::Unmeasured(Case::Unwind))
    }

    /// `_Unwind_SetGR(context, index, value)`。
    pub(super) fn unwind_set_register(&mut self, at: u64, index: u64, value: u64) -> Result<u64, Stop> {
        let mut context = self.context(at)?;
        let register = usize::try_from(index).ok().and_then(|index| context.registers.general.get_mut(index));
        *register.ok_or(Stop::Unmeasured(Case::Unwind))? = value;
        self.put_context(at, &context)?;
        Ok(0)
    }

    /// `_Unwind_GetIP(context)`。
    pub(super) fn unwind_ip(&mut self, context: u64) -> Result<u64, Stop> {
        Ok(self.context(context)?.registers.ip)
    }

    /// `_Unwind_GetIPInfo(context, before)`。
    pub(super) fn unwind_ip_info(&mut self, context: u64, before: u64) -> Result<u64, Stop> {
        let ip = self.unwind_ip(context)?;
        // (呼び出しの枠はシグナルの枠ではないので 0)
        self.give(before, &0_u32.to_le_bytes())?;
        Ok(ip)
    }

    /// `_Unwind_SetIP(context, ip)`。
    pub(super) fn unwind_set_ip(&mut self, at: u64, ip: u64) -> Result<u64, Stop> {
        let mut context = self.context(at)?;
        context.registers.ip = ip;
        self.put_context(at, &context)?;
        Ok(0)
    }

    /// `_Unwind_GetCFA(context)`。
    pub(super) fn unwind_cfa(&mut self, context: u64) -> Result<u64, Stop> {
        let [_, _, _, _, _, _, _, rsp, ..] = self.context(context)?.registers.general;
        Ok(rsp)
    }

    /// `_Unwind_GetRegionStart(context)`。
    pub(super) fn unwind_region_start(&mut self, context: u64) -> Result<u64, Stop> {
        Ok(self.context(context)?.start)
    }

    /// `_Unwind_GetLanguageSpecificData(context)`。
    pub(super) fn unwind_lsda(&mut self, context: u64) -> Result<u64, Stop> {
        Ok(self.context(context)?.lsda)
    }

    /// 呼んだ時の様子 (控えの場所は rsp、その上に積んだ RBX と戻り先)。
    fn started(&mut self, cpu: &Cpu, kind: Kind) -> Result<Unwinding, Stop> {
        let context = cpu.reg(Reg::Rsp);
        let frame = context.wrapping_add(sake_mem::guest::len64(CONTEXT));
        let mut origin = Registers { general: ORDER.map(|reg| cpu.reg(reg)), ip: self.word(frame.wrapping_add(SAVED))? };
        let [_, _, _, _, _, _, _, rsp, ..] = &mut origin.general;
        *rsp = frame.wrapping_add(SAVED).wrapping_add(SAVED);
        Ok(Unwinding { kind, origin, registers: origin, stepped: None, context })
    }

    fn unwind_start(&mut self, cpu: &Cpu, kind: Kind) -> Result<Done, Stop> {
        let unwinding = self.started(cpu, kind)?;
        self.walk(unwinding)
    }

    /// 今の枠から、ゲストを呼ぶ枠か終わりまでたどる。
    fn walk(&mut self, mut unwinding: Unwinding) -> Result<Done, Stop> {
        let image = self.unwind_image()?;
        loop {
            let ip = unwinding.registers.ip;
            if ip == 0 {
                return Ok(ended(&unwinding));
            }
            // (戻り先は呼び出しの次の命令なので、一つ前で引く)
            let pc = ip.wrapping_sub(1);
            let tables = image.tables();
            let frame = tables.frame(pc).map_err(|_| Stop::Unmeasured(Case::Unwind))?;
            unwinding.stepped = match &frame {
                Some(frame) => {
                    let registers = unwinding.registers;
                    let caller = tables.caller(frame, pc, &registers, |at| self.word(at).ok());
                    Some(caller.ok_or(Stop::Unmeasured(Case::Unwind))?)
                }
                None => None,
            };
            let start = frame.as_ref().map(|frame| frame.start).absent(Absent::NotFound, 0);
            let lsda = self.pointed(frame.as_ref().and_then(|frame| frame.lsda))?;
            let context = Context { registers: unwinding.registers, start, lsda };
            match unwinding.kind {
                Kind::Backtrace { callback, argument } => {
                    self.put_context(unwinding.context, &context)?;
                    let args = [unwinding.context, argument, 0, 0, 0];
                    self.libc.local.unwinds.push(unwinding);
                    return Ok(Done::Call { at: callback, args });
                }
                Kind::Raise { exception, phase, .. } => {
                    let Some(stepped) = unwinding.stepped else { return Ok(ended(&unwinding)) };
                    let personality = self.pointed(frame.and_then(|frame| frame.personality))?;
                    if personality != 0 {
                        self.put_context(unwinding.context, &context)?;
                        let [_, _, _, _, _, _, _, rsp, ..] = unwinding.registers.general;
                        let class = self.word(exception)?;
                        let args = [VERSION, u64::from(phase.actions(rsp)), class, exception, unwinding.context];
                        self.libc.local.unwinds.push(unwinding);
                        return Ok(Done::Call { at: personality, args });
                    }
                    unwinding.registers = stepped.caller;
                }
                Kind::Delete => return Err(Stop::Unmeasured(Case::Unwind)),
            }
        }
    }

    /// ゲストの関数が `answer` を返した。
    pub(super) fn unwind_answered(&mut self, answer: u64) -> Result<Done, Stop> {
        let mut unwinding = self.libc.local.unwinds.pop().ok_or(Stop::Unmeasured(Case::Unwind))?;
        let [a, b, c, d, ..] = answer.to_le_bytes();
        let answer = u32::from_le_bytes([a, b, c, d]);
        match unwinding.kind {
            Kind::Delete => Ok(Done::Enter(Box::new(unwinding.origin))),
            Kind::Backtrace { .. } if answer != 0 => Ok(returned(unwinding.origin, u64::from(answer))),
            Kind::Backtrace { .. } => match unwinding.stepped {
                Some(stepped) => {
                    unwinding.registers = stepped.caller;
                    self.walk(unwinding)
                }
                None => Ok(ended(&unwinding)),
            },
            Kind::Raise { exception, phase, returns } => {
                let [_, _, _, _, _, _, _, rsp, ..] = unwinding.registers.general;
                let stepped = unwinding.stepped.ok_or(Stop::Unmeasured(Case::Unwind))?;
                match phase.answered(rsp, answer) {
                    Next::Caller => {
                        unwinding.registers = stepped.caller;
                        self.walk(unwinding)
                    }
                    Next::Restart(phase) => {
                        if let Phase::Cleanup { handler } = phase {
                            self.put_word(exception.wrapping_add(PRIVATE_2), handler)?;
                        }
                        unwinding.kind = Kind::Raise { exception, phase, returns };
                        unwinding.registers = unwinding.origin;
                        self.walk(unwinding)
                    }
                    Next::Install => {
                        let mut registers = self.context(unwinding.context)?.registers;
                        let [_, _, _, _, _, _, _, rsp, ..] = &mut registers.general;
                        *rsp = rsp.wrapping_add(stepped.arguments);
                        Ok(Done::Enter(Box::new(registers)))
                    }
                    Next::Fail(code) if returns => Ok(returned(unwinding.origin, u64::from(code))),
                    Next::Fail(_) | Next::Abort => Ok(Done::Abort),
                }
            }
        }
    }

    /// 表の指す番地。無ければ 0。
    fn pointed(&mut self, to: Option<Personality>) -> Result<u64, Stop> {
        match to {
            Some(Personality::At(at)) => Ok(at),
            Some(Personality::Through(at)) => self.word(at),
            None => Ok(0),
        }
    }

    fn put_word(&mut self, at: u64, value: u64) -> Result<(), Stop> {
        self.give(at, &value.to_le_bytes()).map(drop)
    }

    fn context(&mut self, at: u64) -> Result<Context, Stop> {
        let data = self.take(at, CONTEXT)?;
        data.first_chunk().map(Context::read).ok_or(Stop::Unmeasured(Case::Address))
    }

    fn put_context(&mut self, at: u64, context: &Context) -> Result<(), Stop> {
        self.give(at, &context.bytes()).map(drop)
    }

    /// 実行ファイルの巻き戻しの表 (始めの一回に読んで持つ)。
    fn unwind_image(&mut self) -> Result<Rc<Image>, Stop> {
        if let Some(image) = &self.libc.loaded.unwind {
            return Ok(Rc::clone(image));
        }
        let image = Rc::new(self.read_unwind_image()?);
        self.libc.loaded.unwind = Some(Rc::clone(&image));
        Ok(image)
    }

    fn read_unwind_image(&mut self) -> Result<Image, Stop> {
        let (base, slide) = (self.libc.loaded.header, self.libc.loaded.slide);
        let header = self.take(base, sake_mac_unwind::HEADER)?;
        let size = sake_mac_unwind::described_size(&header).ok_or(Stop::Unmeasured(Case::Unwind))?;
        let commands = self.take(base, size)?;
        let sections = sake_mac_unwind::sections(&commands).ok_or(Stop::Unmeasured(Case::Unwind))?;
        let mut section = |place: Option<sake_mac_unwind::Place>| match place {
            Some(place) => {
                let size = usize::try_from(place.size).map_err(|_| Stop::Unmeasured(Case::Unwind))?;
                let at = place.address.wrapping_add(slide);
                let data = self.take(at, size)?;
                if data.len() < size { Err(Stop::Unmeasured(Case::Address)) } else { Ok((at, data)) }
            }
            None => Ok((0, Vec::new())),
        };
        let (_, unwind_info) = section(sections.unwind_info)?;
        let (eh_address, eh_frame) = section(sections.eh_frame)?;
        Ok(Image { base, unwind_info, eh_address, eh_frame })
    }
}

/// たどり切った時の結果。
fn ended(unwinding: &Unwinding) -> Done {
    match unwinding.kind {
        Kind::Raise { returns: false, .. } => Done::Abort,
        Kind::Raise { .. } | Kind::Backtrace { .. } | Kind::Delete => returned(unwinding.origin, u64::from(reason::END_OF_STACK)),
    }
}
