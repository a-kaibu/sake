//! ゲストの関数を呼ぶ枠を作って、関数の初めへ移す。

use sake_kernel32_core::boundary::{Below, Entry, below, entry_below, fixed_gate, padded};
use sake_kernel32_core::counts::Since;
use sake_kernel32_core::exception::guard::guard_at;
use sake_kernel32_core::memory::regions::At as Displaced;
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_save::Save;
use sake_win64::types::Kind;

use super::*;
use crate::win::win64::{Placed, WideFrame};

/// 32 ビットの関数を呼ぶ、引数の中身を置き終えた枠。
#[derive(Clone, Debug, Save)]
pub(super) struct NarrowFrame {
    /// 入った時の ESP (戻り先の番地)。
    entry: u32,
    /// 引数の語 (左から)。
    values: Vec<u32>,
    /// 移すときに書くもの (中身の後に書く 0 と例外の登録)。
    writes: Vec<(Va, Vec<u8>)>,
    /// 積む例外の登録の番地。
    guard: Option<u32>,
}

/// 呼ぶ枠。
#[derive(Clone, Debug, Save)]
enum Frames {
    /// 32 ビットの関数。
    Narrow(NarrowFrame),
    /// x64 の関数。
    Wide(WideFrame),
}

/// 見張りが戻った後に呼ぶ手続き。引数の中身は置いてある。
#[derive(Clone, Debug, Save)]
pub struct Held {
    target: u32,
    then: Then,
    frame: Frames,
    blocks: Vec<(Va, usize)>,
    shapes: Vec<Kind>,
}

/// ゲストの関数を呼ぶ枠をスタックへ書く: 引数の中身を置き、`entry` に戻り先、その上に値を順に書く。
/// (閉包の中で `?` を続けて書くと Flux が止まるので、名前のある関数にする。)
#[flux_rs::spec(fn(&mut abi::Batch, &[(Va, Vec<u8>)], Va, u32, &[u32]) -> Result<(), MemFault>)]
fn push_frame(mem: &mut abi::Batch<'_, '_>, placed: &[(Va, Vec<u8>)], entry: Va, return_gate: u32, values: &[u32]) -> Result<(), MemFault> {
    for (at, bytes) in placed {
        mem.write(*at, bytes)?;
    }
    mem.write_u32(entry, return_gate)?;
    let mut at = entry;
    for value in values {
        at = at.wrapping_add(4);
        mem.write_u32(at, *value)?;
    }
    Ok(())
}

impl Windows {
    /// ゲストの関数を呼ぶ。[`Then::Observed`] なら先に見張りを呼ぶ。
    pub(super) fn call_guest(&mut self, env: &mut Env<'_>, thread: ThreadId, frame: Frame, callback: Callback) -> Result<(), End> {
        let cpu = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu;
        let esp = cpu.reg(Reg::Esp);
        let Callback { target, args, then } = callback;
        let (then, observer) = match then {
            Then::Observed(observed) => (observed.then, Some((observed.observer, observed.leave))),
            then @ (Then::Result | Then::Value(_) | Then::Calls(_) | Then::Methods(_) | Then::Leaf(_) | Then::Step(_) | Then::StepSingle(_) | Then::LeafSingle(_) | Then::Service | Then::Apcs(_) | Then::CopyProgress(_) | Then::Notify { .. } | Then::Fls { .. }) => (then, None),
        };
        if self.wide_code(target) {
            let (laid, Placed { blocks, shapes }) = match self.lay_wide(env, thread, &args)? {
                Ok(laid) => laid,
                Err(fault) => return self.raise(env, thread, access_violation(cpu.eip, fault)),
            };
            let Some((observer, leave)) = observer else {
                return self.enter_held(env, thread, (frame, esp), Held { target, then, frame: Frames::Wide(laid), blocks, shapes });
            };
            let seen = match self.lay_observed(env, thread, &laid)? {
                Ok(seen) => seen,
                Err(fault) => return self.raise(env, thread, access_violation(cpu.eip, fault)),
            };
            let held = Held { target, then, frame: Frames::Wide(laid), blocks, shapes };
            let first = Held { target: observer, then: leave, frame: Frames::Wide(seen), blocks: Vec::new(), shapes: Vec::new() };
            return self.enter_frame(env, thread, (frame, esp), first, Some(Box::new(held)));
        }
        let guard = then.guards().then(|| guard_at(esp));
        let mut top = Va::new(guard.absent(Absent::Omitted, esp));
        let mut blocks = Vec::new();
        let mut values = Vec::new();
        for arg in &args {
            match arg {
                Arg::Value(value) | Arg::Signed(value) => values.push(*value),
                Arg::Pointer(value) => values.push(crate::win::ticks::return_words_64(*value).0),
                Arg::Double(value) => {
                    let (low, high) = crate::win::ticks::return_words_64(*value);
                    values.extend([low, high]);
                }
                Arg::Exact(value) => values.push(sake_win64::message::narrow(*value).map_err(|_| state("32 ビットの手続きへ渡せない 64 ビットの値"))?),
                Arg::Shaped { narrow: None, .. } => return Err(state("32 ビットの手続きへ渡せない形の中身")),
                Arg::Frame(bytes) => top = Va::new(below(Below { top: top.get(), bytes: *bytes })),
                Arg::Cleared { .. } => {}
                Arg::Block(bytes) | Arg::Record(bytes) | Arg::Linked { bytes, .. } | Arg::Shaped { narrow: Some(bytes), .. } => {
                    top = Va::new(below(Below { top: top.get(), bytes: padded(bytes.len()).ok_or(state("引数の中身が大きすぎる"))? }));
                    blocks.push((top, bytes.len()));
                    values.push(top.get());
                }
            }
        }
        let mut contents = Vec::new();
        let mut block_at = blocks.iter();
        for arg in &args {
            let (bytes, link) = match arg {
                Arg::Value(_) | Arg::Signed(_) | Arg::Pointer(_) | Arg::Double(_) | Arg::Exact(_) | Arg::Shaped { narrow: None, .. } | Arg::Frame(_) | Arg::Cleared { .. } => continue,
                Arg::Block(bytes) | Arg::Record(bytes) | Arg::Shaped { narrow: Some(bytes), .. } => (bytes.clone(), None),
                Arg::Linked { bytes, pointer, target } => (bytes.clone(), Some((*pointer, *target))),
            };
            let (at, _) = *block_at.next().ok_or(state("引数の中身の置き場所"))?;
            let mut bytes = bytes;
            if let Some((pointer, target)) = link {
                let offset = u32::try_from(target).map_err(|_| state("引数の中身の中の位置"))?;
                *bytes.get_mut(pointer..).and_then(<[u8]>::first_chunk_mut::<4>).ok_or(state("引数の中身の中の位置"))? = Displaced { base: at.get(), offset }.address().to_le_bytes();
            }
            contents.push((at, bytes));
        }
        let count = u32::try_from(values.len()).map_err(|_| state("引数の数"))?;
        let entry = entry_below(Entry { top: top.get(), words: count });
        let mut writes = Vec::new();
        for arg in &args {
            if let Arg::Cleared { far, near } = arg {
                let len = usize::try_from(Since { from: u64::from(*near), to: u64::from(*far) }.passed()).map_err(|_| state("消す所の長さ"))?;
                writes.push((Va::new(below(Below { top: entry, bytes: *far })), vec![0; len]));
            }
        }
        if let Some(reg) = guard {
            let handler = self.gate_address(GateTarget::GuardHandler).ok_or(End::Unsupported(Unsupported::TooManyImports))?;
            let next = self.exception_list(env, thread)?;
            writes.push((Va::new(reg), crate::guest::le_bytes(&[next, handler])));
        }
        let observed = match observer {
            Some((observer, leave)) => {
                // 見張りには、手続きの引数を後ろから並べた構造体 (CWPSTRUCT) を中身の下に置いて渡す。
                let [hwnd, message, wparam, lparam] = values[..] else { return Err(state("見張りは引数が四つの手続きに掛ける")) };
                let words = crate::guest::le_bytes(&[lparam, wparam, message, hwnd]);
                let at = below(Below { top: top.get(), bytes: padded(words.len()).ok_or(state("見張りの構造体の長さ"))? });
                contents.push((Va::new(at), words));
                let seen = NarrowFrame { entry: entry_below(Entry { top: at, words: 3 }), values: vec![0, 0, at], writes: Vec::new(), guard: None };
                Some(Held { target: observer, then: leave, frame: Frames::Narrow(seen), blocks: Vec::new(), shapes: Vec::new() })
            }
            None => None,
        };
        if let Err(fault) = abi::batch(self.core.process, env, |mem| push_contents(mem, &contents))? {
            return self.raise(env, thread, access_violation(cpu.eip, fault));
        }
        let held = Held { target, then, frame: Frames::Narrow(NarrowFrame { entry, values, writes, guard }), blocks, shapes: Vec::new() };
        match observed {
            Some(first) => self.enter_frame(env, thread, (frame, esp), first, Some(Box::new(held))),
            None => self.enter_held(env, thread, (frame, esp), held),
        }
    }

    /// 中身を置き終えた手続き `held` の初めへ移す。`back` は元の関数から戻る枠と、積む前の ESP。
    pub(super) fn enter_held(&mut self, env: &mut Env<'_>, thread: ThreadId, back: (Frame, u32), held: Held) -> Result<(), End> {
        self.enter_frame(env, thread, back, held, None)
    }

    fn enter_frame(&mut self, env: &mut Env<'_>, thread: ThreadId, (back, esp): (Frame, u32), Held { target, then, frame, blocks, shapes }: Held, held: Option<Box<Held>>) -> Result<(), End> {
        let eip = self.core.threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.eip;
        let (entry, guard) = match frame {
            Frames::Wide(laid) => {
                if let Err(fault) = self.jump_wide(env, thread, target, &laid)? {
                    return self.raise(env, thread, access_violation(eip, fault));
                }
                (None, None)
            }
            Frames::Narrow(NarrowFrame { entry, values, writes, guard }) => {
                let return_gate = fixed_gate(u32::clamped(CALLBACK_RETURN));
                if let Err(fault) = abi::batch(self.core.process, env, |mem| push_frame(mem, &writes, Va::new(entry), return_gate, &values))? {
                    return self.raise(env, thread, access_violation(eip, fault));
                }
                (Some(entry), guard)
            }
        };
        let thread_state = self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?;
        thread_state.callbacks.push(Saved { then, frame: back, esp, blocks, shapes, held });
        if let Some(entry) = entry {
            thread_state.cpu.set_reg(Reg::Esp, entry);
            thread_state.cpu.eip = target;
        }
        if let Some(reg) = guard {
            self.set_exception_list(env, thread, reg)?;
        }
        env.kernel.continue_thread(thread)?;
        Ok(())
    }
}

/// 引数の中身を書く。
#[flux_rs::spec(fn(&mut abi::Batch, &[(Va, Vec<u8>)]) -> Result<(), MemFault>)]
fn push_contents(mem: &mut abi::Batch<'_, '_>, contents: &[(Va, Vec<u8>)]) -> Result<(), MemFault> {
    for (at, bytes) in contents {
        mem.write(*at, bytes)?;
    }
    Ok(())
}
