//! x86: EBP の鎖。

use sake_num::{Absent, OrAbsent};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::frame::StackFrame;
use super::source::{Entry, Images, Source, Stop};
use super::Walked;
use crate::cases::ImagehlpCase;

/// x86 の CONTEXT の Ebp・Eip・Esp の位置。
const EBP: u32 = 0xB4;
const EIP: u32 = 0xB8;
const ESP: u32 = 0xC4;

/// `at` の 4 バイト。
fn word<I: Images>(source: &mut Source<'_, '_, I>, at: u64) -> Result<Option<u32>, Stop> {
    Ok(source.bytes(at, 4)?.map(|bytes| u32::from_le_bytes(sake_num::field(&bytes, 0))))
}

/// フレームの戻り先と、その後ろの 4 語。
fn contents<I: Images>(source: &mut Source<'_, '_, I>, frame: &mut StackFrame) -> Result<(), Stop> {
    if frame.frame == 0 {
        return Ok(());
    }
    frame.back = word(source, frame.frame.wrapping_add(4))?.map(u64::from).absent(Absent::Windows("stackframe"), 0);
    let params = source.bytes(frame.frame.wrapping_add(8), 16)?;
    for (param, at) in frame.params.iter_mut().zip((0_usize..).step_by(4)) {
        *param = params.as_ref().map(|bytes| u64::from(u32::from_le_bytes(sake_num::field(bytes, at)))).absent(Absent::Windows("stackframe"), 0);
    }
    Ok(())
}

/// 一フレーム辿る。
pub(super) fn step<I: Images>(source: &mut Source<'_, '_, I>, before: &StackFrame, context: Va) -> Result<Walked, Stop> {
    let mut frame = *before;
    // 次のフレームの EBP。初めの呼び出しはレジスタを書かない。
    let mut next = None;
    if before.walked {
        let Some(above) = word(source, before.frame)? else { return Ok(Walked::end(Some(WinError::PARTIAL_COPY))) };
        if before.back == 0 {
            return Ok(Walked::end(Some(WinError::SUCCESS)));
        }
        frame.pc = before.back;
        frame.stack = u64::from(sake_num::low_word(before.frame).wrapping_add(8));
        frame.frame = u64::from(above);
        next = Some(above);
    } else if frame.frame == 0 {
        return Err(Halt::Refused(ImagehlpCase::ZeroFrame.into()).into());
    }
    // 下へ戻る鎖と読めない鎖は、スタックの下を指すフレームにして終わりにする。
    let broken = frame.frame != 0 && next.is_some() && (frame.frame < frame.stack || word(source, frame.frame.wrapping_add(4))?.is_none());
    if matches!(source.table(frame.pc)?, Entry::Found(_)) {
        return Err(Halt::Refused(ImagehlpCase::FpoRecord.into()).into());
    }
    // Windows は FPO の記録が無い番地で、基底の関数も呼ぶ。
    source.module(frame.pc)?;
    frame.back = 0;
    frame.params = [0; 4];
    if broken {
        frame.frame = frame.stack.wrapping_sub(4);
    }
    contents(source, &mut frame)?;
    if broken {
        frame.back = 0;
    }
    let registers = match next {
        Some(ebp) if context.get() != 0 => Some(registers(source, context, [ebp, sake_num::low_word(frame.pc), sake_num::low_word(frame.stack)])?),
        Some(_) | None => None,
    };
    Ok(Walked { moved: true, frame: Some(frame), context: registers, error: None })
}

/// Ebp・Eip・Esp を替えた CONTEXT の像 (先頭から Esp まで)。
fn registers<I: Images>(source: &mut Source<'_, '_, I>, context: Va, [ebp, eip, esp]: [u32; 3]) -> Result<Vec<u8>, Halt> {
    let mut image = source.guest.read_vec(context, sake_num::host_len(ESP.wrapping_add(4)))?;
    for (at, value) in [(EBP, ebp), (EIP, eip), (ESP, esp)] {
        let at = sake_num::host_len(at);
        if let Some(field) = image.get_mut(at..at.wrapping_add(4)) {
            field.copy_from_slice(&value.to_le_bytes());
        }
    }
    Ok(image)
}
