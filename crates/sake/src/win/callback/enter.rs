//! ゲストの関数を呼ぶ枠を作って、関数の初めへ移す。

use sake_kernel32_core::boundary::{Below, Entry, below, entry_below, fixed_gate, padded};
use sake_kernel32_core::counts::Since;
use sake_kernel32_core::exception::guard::guard_at;
use sake_kernel32_core::memory::regions::At as Displaced;
use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_save::Save;
use sake_win64::types::Kind;
use smallvec::SmallVec;

use super::*;
use crate::win::win64::{Placed, WideFrame};

/// 引数の語 (左から)。ウィンドウの手続きを呼ぶ数なら置き場を確保しない。
type Words = SmallVec<[u32; 8]>;

/// 32 ビットの関数を呼ぶ、引数の中身を置き終えた枠。
#[derive(Clone, Debug, Save)]
pub(super) struct NarrowFrame {
    /// 入った時の ESP (戻り先の番地)。
    entry: u32,
    /// 引数の語 (左から)。
    values: Words,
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

/// 32 ビットのスタックに置く引数。
struct NarrowLaid {
    /// 置く中身。
    contents: Vec<(Va, Vec<u8>)>,
    /// 手続きの戻りで読み戻す中身の場所と長さ (引数の順)。
    blocks: Vec<(Va, usize)>,
    /// 引数の語 (左から)。
    values: Words,
    /// 中身の下の番地。
    top: u32,
}

/// 引数 `args` を `start` の下に並べる。
fn lay_narrow(args: &[Arg], start: u32) -> Result<NarrowLaid, End> {
    let mut top = Va::new(start);
    let mut blocks = Vec::new();
    let mut values = Words::new();
    for arg in args {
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
    for arg in args {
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
    Ok(NarrowLaid { contents, blocks, values, top: top.get() })
}

/// 32 ビットの見張りの枠と、書く中身。手続きの引数を後ろから並べた構造体 (CWPSTRUCT) を中身の下に置く。引数の中身を指す LPARAM には
/// 見張り用の写しを渡す (実機のフックが CREATESTRUCT を書き換えても手続きに見えない)。
fn observed_narrow(contents: &[(Va, Vec<u8>)], values: &[u32], below_of: u32) -> Result<(NarrowFrame, Vec<(Va, Vec<u8>)>), End> {
    let [hwnd, message, wparam, mut lparam] = *values else { return Err(state("見張りは引数が四つの手続きに掛ける")) };
    let mut top = below_of;
    let mut writes = Vec::new();
    if let Some((_, bytes)) = contents.iter().find(|(at, _)| at.get() == lparam) {
        top = below(Below { top, bytes: padded(bytes.len()).ok_or(state("引数の中身の写しが大きすぎる"))? });
        lparam = top;
        writes.push((Va::new(top), bytes.clone()));
    }
    let words = crate::guest::le_bytes(&[lparam, wparam, message, hwnd]);
    let at = below(Below { top, bytes: padded(words.len()).ok_or(state("見張りの構造体の長さ"))? });
    writes.push((Va::new(at), words));
    Ok((NarrowFrame { entry: entry_below(Entry { top: at, words: 3 }), values: SmallVec::from_slice(&[0, 0, at]), writes: Vec::new(), guard: None }, writes))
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
        let mut room = [const { Arg::Value(0) }; 4];
        let args = args.listed(&mut room);
        let (then, observer) = match then {
            Then::Observed(observed) => (observed.then, Some((observed.observer, observed.leave))),
            then @ (Then::Result | Then::Value(_) | Then::Methods(_) | Then::Leaf(_) | Then::Step(_) | Then::StepSingle(_) | Then::StepGuarded(_) | Then::LeafSingle(_) | Then::Service | Then::Apcs(_) | Then::Notify { .. } | Then::Fls { .. }) => (then, None),
        };
        let (held, narrow) = if self.wide_code(target) {
            let (laid, Placed { blocks, shapes }) = match self.lay_wide(env, thread, args)? {
                Ok(laid) => laid,
                Err(fault) => return self.raise(env, thread, access_violation(cpu.eip, fault)),
            };
            (Held { target, then, frame: Frames::Wide(laid), blocks, shapes }, None)
        } else {
            let guard = then.guards().then(|| guard_at(esp));
            let NarrowLaid { contents, blocks, values, top } = lay_narrow(args, guard.absent(Absent::Omitted, esp))?;
            let count = u32::try_from(values.len()).map_err(|_| state("引数の数"))?;
            let entry = entry_below(Entry { top, words: count });
            let mut writes = Vec::new();
            for arg in args {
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
            if let Err(fault) = abi::batch(self.core.process, env, |mem| push_contents(mem, &contents))? {
                return self.raise(env, thread, access_violation(cpu.eip, fault));
            }
            let frame = Frames::Narrow(NarrowFrame { entry, values: values.clone(), writes, guard });
            (Held { target, then, frame, blocks, shapes: Vec::new() }, Some(NarrowLaid { contents, blocks: Vec::new(), values, top }))
        };
        let Some((observer, leave)) = observer else { return self.enter_held(env, thread, (frame, esp), held) };
        // 見張りの幅は手続きの幅と違うことがある (x64 のプログラムのフックと、sake の持つコントロールの手続き)。
        let seen = if self.wide_code(observer) {
            // 32 ビットの手続きの引数の中身は置いてあるので、見張りが動く間は ESP をその下に下げる (見張りの中の API の
            // 呼び出しが中身を壊さないように)。
            if let Some(laid) = &narrow {
                self.core.threads.get_mut(&thread).ok_or(state("スレッドの状態が無い"))?.cpu.set_reg(Reg::Esp, laid.top);
            }
            let (laid, Placed { blocks, .. }) = match self.lay_wide(env, thread, args)? {
                Ok(laid) => laid,
                Err(fault) => return self.raise(env, thread, access_violation(cpu.eip, fault)),
            };
            match self.lay_observed(env, thread, &laid, &blocks)? {
                Ok(seen) => Frames::Wide(seen),
                Err(fault) => return self.raise(env, thread, access_violation(cpu.eip, fault)),
            }
        } else {
            let NarrowLaid { contents, values, top, .. } = narrow.ok_or(state("32 ビットの見張りと 64 ビットの手続き"))?;
            let (seen, writes) = observed_narrow(&contents, &values, top)?;
            if let Err(fault) = abi::batch(self.core.process, env, |mem| push_contents(mem, &writes))? {
                return self.raise(env, thread, access_violation(cpu.eip, fault));
            }
            Frames::Narrow(seen)
        };
        let first = Held { target: observer, then: leave, frame: seen, blocks: Vec::new(), shapes: Vec::new() };
        self.enter_frame(env, thread, (frame, esp), first, Some(Box::new(held)))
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
