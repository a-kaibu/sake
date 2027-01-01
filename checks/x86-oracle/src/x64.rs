//! 64 ビットの参照実行器 (sake-x64) と、実 CPU か形式意味論の模型との差分試験。
//!
//! 無作為なバイト列と無作為な状態で一命令ずつ両方に実行させ、止まった理由、全てのレジスタ、RIP、フラグ (仕様が定めていない
//! ビットを除く)、メモリを比べる。命令の種類を手で並べないので、解読できる命令は全て同じ試験に入る。

use std::collections::BTreeMap;

use sake_cpu::Flags;
use sake_cpu::alu::{Shift, low32};
use sake_cpu::inst::sse::Float;
use sake_cpu::inst::mmx::Mmx;
use sake_cpu::inst::x87::{Layout, X87};
use sake_cpu::sse::Mxcsr;
use sake_harness::decoder::LEGACY_PREFIXES;
use sake_isa::{Access, Addr64, Bus, Cause, MemFault};
use sake_x64::decode::{DecodeError, decode};
use sake_x64::exec::{Exit, step};
use sake_x64::inst::sse::{Binary, Sse};
use sake_cpu::segment::loads_in_long_mode;
use sake_cpu::segmented::SegReg;
use sake_x64::inst::{AddrSize, Base, Branch, Count, Inst, MemRef, Op, Place, Rep, Seg, SelectorMove, Stack, StrOp, Target, Trap, Value};
use sake_x64::{Cpu, High, Reg, Width, XmmReg, canonical};
use crate::PAGE;
use crate::sail::{Sail, Vendor};
use crate::traced::{CODE, DATA, FROZEN, MAPS, State, Stop, Traced, X87State};
use crate::x87;

mod three_byte;
mod model;
use model::{Model, stop};
mod cases;
mod system;
mod far;
use cases::{XMM, Rng, bytes, PATTERN, x87_state, state};
mod peer;
pub use peer::{vendor, Peer};
use peer::{differs_by_cpu, known};

/// 一つの試験で比べる命令の数。
const CASES: u64 = 400_000;
/// ptrace で与えて比べるセグメントレジスタ。
const LOADED: [SegReg; 4] = [SegReg::Ds, SegReg::Es, SegReg::Fs, SegReg::Gs];
/// 比べるフラグ: 状態、DF、NT、AC、ID。TF は一命令ずつ進めるために OS が使い、IF と RF は利用者のものでない。
const COMPARED: u32 = Flags::STATUS | Flags::DF | 1 << 14 | 1 << 18 | 1 << 21;

/// 利用者のコードは変えられるが、ptrace では変えられないフラグ (NT・ID)。
const KEPT: u32 = 1 << 14 | 1 << 21;

/// 一命令ずつ進められる相手。
pub trait Machine {
    /// 番目 `index` の頁の並び ([`MAPS`] の順) の内容。
    fn page(&mut self, index: usize) -> &mut [u8];
    /// `state` から一命令だけ進め、止まった理由を返す。
    fn step(&mut self, state: &mut State) -> Stop;
    /// 頁の並びの外なのに、`addr` に触れても例外にならないか。
    fn owns(&self, addr: u64) -> bool;
    /// 正準の番地が 57 ビットか (5 段のページ表)。
    fn wide(&mut self) -> bool;
}

impl Machine for Traced {
    fn owns(&self, addr: u64) -> bool {
        self.owns(addr)
    }

    fn wide(&mut self) -> bool {
        self.wide()
    }

    fn page(&mut self, index: usize) -> &mut [u8] {
        self.page(index)
    }

    fn step(&mut self, state: &mut State) -> Stop {
        self.step(state)
    }
}

impl Machine for Sail {
    fn owns(&self, _: u64) -> bool {
        false
    }

    fn wide(&mut self) -> bool {
        false
    }

    fn page(&mut self, index: usize) -> &mut [u8] {
        self.page(index)
    }

    fn step(&mut self, state: &mut State) -> Stop {
        self.step(state)
    }
}

/// 57 ビットの番地の CPU が、48 ビットでだけ正準でない番地のために、sake-x64 (48 ビット) の `want` と違う `got` で止まったか。`rip` は
/// その後の命令の番地。48 ビットの CPU なら #GP・#SS になる番地が、57 ビットの CPU では頁の無い番地になり、分岐先にもなれる。
#[must_use]
pub const fn beyond_48_bits(want: Stop, got: Stop, rip: u64) -> bool {
    /// 一つの命令が触れる最も長い範囲 (FXSAVE の像)。
    const LONGEST: u64 = 512;
    let refused = matches!(want, Stop::Protection | Stop::Stack);
    refused
        && match got {
            Stop::Page(addr) => !canonical(addr) || !canonical(addr.wrapping_add(LONGEST)),
            Stop::Done => !canonical(rip),
            // 57 ビットでは正準なので、次に調べる 16 の倍数の例外になる。
            Stop::Protection => matches!(want, Stop::Stack),
            _ => false,
        }
}

/// 一つの種の命令の列を比べ、食い違いを種類ごとに一つずつ返す。`peer` は `traced` の種類。
fn compare(mut traced: impl Machine, peer: Peer, seed: u64, cases: u64, source: Source) -> (u64, BTreeMap<String, String>) {
    let mut rng = Rng(sake_harness::Rng::new(seed));
    let (mut found, mut compared) = (BTreeMap::new(), 0u64);
    // OS は ptrace で NT と ID を変えさせないので、前の命令 (POPF) が残した値から始める。
    let mut kept = 0u32;
    let wide = traced.wide();
    let mut model = Model::fill(&mut rng, &[]);
    for (index, page) in model.0.iter().enumerate() {
        traced.page(index).copy_from_slice(page);
    }
    while compared < cases {
        let bytes = source(&mut rng);
        let inst = decode(&bytes, CODE.at);
        match inst {
            Err(DecodeError::Unsupported | DecodeError::Short) => continue,
            // sake-x64 が #UD にする拡張の命令は、CPU の機能と仮想機械かどうかで答えが替わる。
            Err(DecodeError::Invalid) if peer::machine_extension(&bytes) => continue,
            Ok(_) | Err(DecodeError::Invalid | DecodeError::TooLong) if !peer.model() && peer::segment_prefixed_system(&bytes) => continue,
            Ok(_) | Err(DecodeError::Invalid | DecodeError::TooLong) if !peer.intel() && peer::amd_system(&bytes) => continue,
            Ok(inst) if differs_by_cpu(inst.op, &bytes, peer) => continue,
            Ok(_) | Err(DecodeError::Invalid | DecodeError::TooLong) => {}
        }
        let float = match inst {
            Ok(Inst { op: Op::X87 { op, .. }, .. }) => Some(op),
            _ => None,
        };
        let mut before = state(&mut rng, inst.ok());
        if float.is_some_and(|op| x87::differs_between_cpus(op, &before.fpu)) {
            continue;
        }
        if let Ok(Inst { op: Op::Sse(Sse::RestoreAll { .. }), .. }) = inst
            && rng.0.chance()
        {
            // 半分は、どの揃った番地の像でも MXCSR の予約のビットを 0 にする。
            for page in [&mut model.0[1][..], traced.page(1)] {
                page.as_chunks_mut::<16>().0.iter_mut().for_each(|line| line[10..12].fill(0));
            }
        }
        before.flags = before.flags.with(sake_cpu::Masked { mask: KEPT, value: kept });
        model.set_code(&bytes);
        traced.page(0)[..bytes.len()].copy_from_slice(&bytes);
        // POP で読み込むセレクタは、半分は表の番号の近くから選ぶ。
        if let Ok(Inst { op: Op::Stack(Stack::PopSelector { .. }), .. }) = inst
            && let Some(at) = DATA.offset(before.reg(Reg::Rsp))
            && at + 8 <= DATA.len
            && rng.0.chance()
        {
            let value = rng.below(0x90).to_le_bytes();
            model.0[1][at..at + 8].copy_from_slice(&value);
            traced.page(1)[at..at + 8].copy_from_slice(&value);
        }

        far::seed(&mut rng, inst.ok(), &before, &mut model, &mut traced);
        let mut ours = before;
        let answer = step(&mut ours, &mut model);
        let want = match answer {
            // 記述子の表を調べて終える (Linux の実行の統括と同じ)。
            Err(Exit::LoadSegment(load)) => {
                if loads_in_long_mode(load.register(), load.selector()) {
                    let _: Option<Trap> = ours.load_segment(load);
                    Stop::Done
                } else {
                    Stop::Protection
                }
            }
            Err(Exit::System(request)) => match system::finish(&mut ours, &mut model, traced.page(0), peer, request) {
                Some(want) => want,
                None => continue,
            },
            Err(Exit::Far(request)) => match far::finish(inst.ok(), peer, &mut ours, &mut model, request) {
                Some(want) => want,
                None => continue,
            },
            other => match stop(other.err()) {
                Some(want) => want,
                None => continue,
            },
        };
        if matches!(want, Stop::Page(addr) if traced.owns(addr)) {
            continue;
        }
        compared += 1;
        let mut native = State {
            regs: Reg::ALL.map(|reg| before.reg(reg)),
            rip: before.rip,
            flags: u64::from(before.flags.bits()),
            fs_base: before.fs_base,
            gs_base: before.gs_base,
            selectors: LOADED.map(|sreg| before.selectors.get(sreg)),
            xmm: XMM.map(|reg| before.xmm(XmmReg::from_bits(reg))),
            mxcsr: before.mxcsr.get(),
            x87: x87_state(&before),
        };
        let got = traced.step(&mut native);
        // CPU は、FXRSTOR で載せる FIP の最も上の番地のビットを上へ広げる。57 ビットの番地を持つ CPU では、4 段のページ表を使って
        // いてもビット 56 になる。sake-x64 の番地は 48 ビット。
        native.x87.ip = (native.x87.ip.cast_signed() << 16 >> 16).cast_unsigned();

        // 一命令ずつ進めるために OS が立てた TF を、PUSHF はメモリへ積む。
        if let Ok(Inst { op: Op::Stack(Stack::Pushf { .. }), .. }) = inst
            && let Some(at) = DATA.offset(ours.reg(Reg::Rsp).wrapping_add(1))
            && got == Stop::Done
        {
            traced.page(1)[at] &= !1;
        }
        let compared_flags = COMPARED & !answer.map_or(0, |stepped| stepped.undefined) & !peer.undefined(inst.ok(), &before, &ours);
        let known = known(inst.ok(), &before, got);
        let same_regs = Reg::ALL.iter().zip(native.regs).all(|(reg, value)| (value ^ ours.reg(*reg)) & known(*reg) == 0) && native.rip == ours.rip;
        let same_simd = native.mxcsr == ours.mxcsr.get() && XMM.iter().zip(native.xmm).all(|(reg, value)| value == ours.xmm(XmmReg::from_bits(*reg)));
        // MMX の書き込みが失敗したときに TOP が 0 になるのは Intel の CPU だけ (仕様書には無い)。
        let kept_top = peer != Peer::Cpu(Vendor::Intel) && matches!(inst, Ok(Inst { op: Op::Mmx { .. }, .. })) && matches!(want, Stop::Page(_) | Stop::Protection | Stop::Stack);
        let same_x87 = kept_top || x87::agree(float, peer.pointers(inst.ok().map(|inst| inst.op)), &x87_state(&ours), &native.x87);
        let flags = u32::try_from(native.flags).unwrap();
        kept = flags & KEPT;
        // x87 の長い書き込みがページをまたいで失敗したとき、前のページの分を書くかを仕様書は定めていない (sake は書かない)。
        let torn = float.is_some() && matches!(want, Stop::Page(_));
        // AMD の CPU は、隠していない例外で書かない FST などでも、番地を先に調べる (Intel の CPU は番地に触れない)。
        let address_first = !peer.intel() && float.is_some() && ours.fpu.pending() && want == Stop::Done && matches!(got, Stop::Page(_) | Stop::Protection | Stop::Stack);
        // AMD の CPU は MXCSR のビット 17 (揃っていないオペランドを許す) を持つので、それを立てる値を読んでも #GP にならない。
        let misaligned_mode = !peer.intel() && want == Stop::Protection && got == Stop::Done && native.mxcsr & 1 << 17 != 0;
        let excused = address_first || misaligned_mode || wide && beyond_48_bits(want, got, native.rip);
        if torn || excused {
            for (index, page) in model.0.iter().enumerate() {
                traced.page(index).copy_from_slice(page);
            }
        }
        if excused {
            continue;
        }
        let same_flags = (flags ^ ours.flags.bits()) & compared_flags == 0;
        let same_memory = (0..MAPS.len()).all(|index| traced.page(index) == model.0[index]);
        let same_selectors = peer.model() || native.selectors == LOADED.map(|sreg| ours.selectors.get(sreg)) && (native.fs_base, native.gs_base) == (ours.fs_base, ours.gs_base);
        let same_stop = peer.accepts(inst.ok().map(|inst| inst.op), &bytes, got, want);
        if !(same_stop && same_regs && same_simd && same_x87 && same_flags && same_memory && same_selectors) {
            let name = inst.map_or_else(|error| format!("{error:?}"), |inst| format!("{:?}", inst.op).chars().take_while(char::is_ascii_alphanumeric).collect());
            let kind = format!("{name} 理由 {same_stop} レジスタ {same_regs} SSE {same_simd} x87 {same_x87} フラグ {same_flags} メモリ {same_memory} セグメント {same_selectors}");
            found.entry(kind).or_insert_with(|| {
                format!("{bytes:02x?}\n  {inst:x?}\n  前 {before:x?}\n  sake {want:x?} {ours:x?}\n  CPU  {got:x?} {native:x?}\n  フラグの差 {:#x}", (flags ^ ours.flags.bits()) & compared_flags)
            });
            // 食い違いを次の命令へ持ち越さない。
            for (index, page) in model.0.iter().enumerate() {
                traced.page(index).copy_from_slice(page);
            }
        }
    }
    (compared, found)
}

/// 命令のバイト列を作る関数。
type Source = fn(&mut Rng) -> [u8; 15];

/// 種ごとに別のスレッドと別の相手で比べ、食い違いが無いことを確かめる。
///
/// # Panics
///
/// 食い違いがあれば、種類ごとに一つずつ見せて。
pub fn agree<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer) {
    agree_on(machine, peer, bytes);
}

/// 遠い分岐、呼び出し、復帰、IRET だけを、[`agree`] と同じように比べる。
///
/// # Panics
///
/// 食い違いがあれば、種類ごとに一つずつ見せて。
pub fn agree_far<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer) {
    agree_on(machine, peer, far::bytes);
}

fn agree_on<M: Machine>(machine: impl Fn() -> M + Clone + Send + 'static, peer: Peer, source: Source) {
    let workers: Vec<_> = (0..4)
        .map(|seed| {
            let machine = machine.clone();
            std::thread::spawn(move || compare(machine(), peer, 0x6436_0000 + seed, CASES, source))
        })
        .collect();
    let mut found = BTreeMap::new();
    for worker in workers {
        let (compared, more) = worker.join().unwrap();
        assert_eq!(compared, CASES);
        found.extend(more);
    }
    let shown: Vec<String> = found.iter().map(|(kind, message)| format!("{kind}\n  {message}")).collect();
    assert!(found.is_empty(), "{} 通りの食い違い ({peer:?}):\n{}", found.len(), shown.join("\n"));
}

