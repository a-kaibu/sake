//! 遠い分岐、呼び出し、復帰、IRET の場合を作り、参照実行器の側を Linux の記述子の表で終える。

use sake_cpu::segment::LinuxTable;
use sake_x64::exec::{FarRequest, FarStop};
use sake_x64::inst::FarOp;

use super::*;

/// 遠い命令だけのバイト列。番号の前には、幅を変える接頭辞を付ける。
pub(super) fn bytes(rng: &mut Rng) -> [u8; 15] {
    let mut head: Vec<u8> = Vec::new();
    head.extend(rng.pick(&[None, None, Some(0x66)]));
    head.extend(rng.pick(&[None, Some(0x48), Some(0x48)]));
    match rng.below(5) {
        0 => head.push(0xCB),
        1 => head.push(0xCA),
        2 => head.push(0xCF),
        field => {
            // FF /3 と /5 のメモリの形。
            let field = if field == 3 { 3 } else { 5 };
            let mode = rng.pick(&[0u8, 1, 2]);
            head.extend([0xFF, mode << 6 | field << 3 | rng.below(8) as u8]);
        }
    }
    let mut bytes: [u8; 15] = std::array::from_fn(|_| rng.0.byte());
    bytes[..head.len()].copy_from_slice(&head);
    bytes
}

/// 両方のメモリの `addr` に `data` を書く。頁の外と命令の頁は捨てる。
fn poke(model: &mut Model, traced: &mut impl Machine, addr: u64, data: &[u8]) {
    for (at, byte) in (0u64..).zip(data) {
        for (index, map) in MAPS.iter().enumerate().skip(1) {
            if let Some(offset) = map.offset(addr.wrapping_add(at)) {
                model.0[index][offset] = *byte;
                traced.page(index)[offset] = *byte;
            }
        }
    }
}

/// 移った先の番地。時々、正準でない番地や無い頁にする。
fn target(rng: &mut Rng) -> u64 {
    match rng.below(8) {
        0 => 0x8000_0000_0000_0000,
        1 => rng.0.next(),
        _ => CODE.at + rng.below(64),
    }
}

/// 移れるセレクタと移れないセレクタ。
fn selector(rng: &mut Rng) -> u64 {
    match rng.below(8) {
        0..=3 => 0x33,
        4 => rng.pick(&[0x30, 0x32]),
        5 => rng.pick(&[0, 3, 0x10, 0x2B, 0x37, 0x1_0033]),
        _ => rng.below(0x90),
    }
}

/// 命令 `inst` の読むメモリに、時々うまく移れる値を置く。
pub(super) fn seed(rng: &mut Rng, inst: Option<Inst>, before: &Cpu, model: &mut Model, traced: &mut impl Machine) {
    let Some(Inst { op: Op::Far(op), len, .. }) = inst else { return };
    if rng.below(4) == 0 {
        return;
    }
    let words = |rng: &mut Rng, model: &mut Model, traced: &mut _, at: u64, width: Width, values: &[u64]| {
        let mut at = at;
        for value in values {
            let _ = rng;
            poke(model, traced, at, &value.to_le_bytes()[..usize::from(width.bytes())]);
            at = at.wrapping_add(u64::from(width.bytes()));
        }
    };
    match op {
        FarOp::Jump { width, src } | FarOp::Call { width, src } => {
            let base = match src.base {
                Base::None => 0,
                Base::Reg(reg) => before.reg(reg),
                Base::Rip => before.rip.wrapping_add(u64::from(len)),
            };
            let index = src.index.map_or(0, |(reg, scale)| before.reg(reg) << scale);
            let mut offset = base.wrapping_add(index).wrapping_add(src.disp);
            if src.addr == AddrSize::A32 {
                offset &= 0xFFFF_FFFF;
            }
            let at = offset.wrapping_add(match src.seg {
                Seg::Flat => 0,
                Seg::Fs => before.fs_base,
                Seg::Gs => before.gs_base,
            });
            let goal = target(rng);
            words(rng, model, traced, at, width, &[goal]);
            let chosen = selector(rng).to_le_bytes();
            poke(model, traced, at.wrapping_add(u64::from(width.bytes())), &chosen[..2]);
        }
        FarOp::Return { width, .. } => {
            let values = [target(rng), selector(rng)];
            words(rng, model, traced, before.reg(Reg::Rsp), width, &values);
        }
        FarOp::InterruptReturn { width } => {
            // TF はトレーサーが使うので立てない。
            let flags = rng.0.next() & !0x100;
            let stack = if rng.0.chance() { DATA.at + rng.below(DATA.len as u64) } else { rng.0.next() };
            let data = if rng.below(4) == 0 { selector(rng) } else { 0x2B };
            let values = [target(rng), selector(rng), flags, stack, data];
            words(rng, model, traced, before.reg(Reg::Rsp), width, &values);
        }
    }
}

/// 参照実行器から見たメモリの `addr` の 1 バイト。頁の外は `None`。
fn byte(model: &Model, addr: u64) -> Option<u8> {
    MAPS.iter().zip(&model.0).find_map(|(map, page)| map.offset(addr).map(|at| page[at]))
}

/// AMD の CPU が読む遠い復帰と IRET の枠が全て読めるか。
///
/// AMD の CPU は CS と SS を幅の語のまま読み (Intel は下の 16 ビット)、戻り先の CS の RPL が 3 でない復帰は、セレクタを
/// 調べる前に引数の先の SS と RSP を読む。読み出しの順も Intel と違いうるので、どれかが読めない場合は比べない
/// (読めない場合は Intel の CPU で比べる)。
fn amd_frame_readable(op: FarOp, rsp: u64, model: &Model) -> bool {
    let (width, words): (Width, [u64; 5]) = match op {
        FarOp::Jump { .. } | FarOp::Call { .. } => return true,
        FarOp::Return { width, release } => {
            let size = u64::from(width.bytes());
            let outer = 2 * size + u64::from(release);
            (width, [0, size, outer, outer + size, 0])
        }
        FarOp::InterruptReturn { width } => {
            let size = u64::from(width.bytes());
            (width, [0, size, 2 * size, 3 * size, 4 * size])
        }
    };
    words.iter().all(|word| (0..u64::from(width.bytes())).all(|at| byte(model, rsp.wrapping_add(*word).wrapping_add(at)).is_some()))
}

/// Linux の実行の統括と同じように終えた、参照実行器の止まった理由。32 ビットのコードへ移る命令は比べない。
///
/// RSP がオペランドの幅に揃っていず、積んである RFLAGS の AC が立っている IRET も比べない。CPU はフラグを載せた後の
/// RSP と SS の読み出しで #AC を起こすが、仮想機械はこの #AC を利用者へ届けられず、命令を繰り返し続ける。
pub(super) fn finish(inst: Option<Inst>, peer: Peer, ours: &mut Cpu, model: &mut Model, request: FarRequest) -> Option<Stop> {
    if let Some(Inst { op: Op::Far(op), .. }) = inst
        && peer == Peer::Cpu(Vendor::Amd)
        && !amd_frame_readable(op, ours.reg(Reg::Rsp), model)
    {
        return None;
    }
    if let Some(Inst { op: Op::Far(FarOp::InterruptReturn { width }), .. }) = inst
        && ours.reg(Reg::Rsp) & u64::from(width.bytes() - 1) != 0
        && byte(model, ours.reg(Reg::Rsp).wrapping_add(2 * u64::from(width.bytes()) + 2)).is_some_and(|flags| flags & 4 != 0)
        && width != Width::W16
    {
        return None;
    }
    Some(match ours.transfer_far(model, &LinuxTable, request) {
        Ok(_) => Stop::Done,
        Err(FarStop::Trap(Trap::Stack)) => Stop::Stack,
        Err(FarStop::Trap(_) | FarStop::Selector(_)) => Stop::Protection,
        Err(FarStop::Fault(fault)) => Stop::Page(fault.addr.get()),
        Err(FarStop::Compatibility(_)) => return None,
    })
}
