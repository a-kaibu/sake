//! 隠していない例外 (Intel SDM 8.6・8.7): 状態語に ES と B を立て、FOP と FDP を書き、例外の種類で
//! 行き先を変えるかを決める。#MF は次の待つ命令が始めるときに起こす。
//!
//! - 無効な演算・非正規化数の相手・0 での割り算 (計算の前の例外): 行き先 (レジスタ・メモリ) も TOP も
//!   変えず、計算の前の例外のフラグだけを立てる。比べる命令の条件の符号と EFLAGS は書く (実機で確かめた)。
//! - 上位桁あふれ・下位桁あふれ: 行き先がレジスタなら、指数を 24576 ずらして丸めた値を書く。行き先が
//!   メモリなら書かず、TOP も変えない。
//! - 不正確: 隠したときと同じ結果を書く。

use crate::f80::{Exceptions, F80, Rounded};
use crate::inst::x87::{Operand, X87};
use crate::fpu::{C0, C2, C3, EXCEPTIONS, STACK_FAULT};
use crate::inst::MemRef;

use super::super::{Bus, Ctx, Done, offset_of};
use super::Raised;

/// 計算の前に決まる例外 (無効な演算・非正規化数の相手・0 での割り算)。
const BEFORE: u16 = Exceptions::INVALID.bits() | Exceptions::DENORMAL.bits() | Exceptions::ZERO_DIVIDE.bits();
/// 結果の大きさで決まる例外 (上位桁あふれ・下位桁あふれ)。
const RANGE: u16 = Exceptions::OVERFLOW.bits() | Exceptions::UNDERFLOW.bits();

/// 条件の符号のうち C1 を除くもの。
const CONDITION: u16 = C0 | C2 | C3;

/// ずらした値を書くときの、値・例外・切り上げ。
pub(super) struct Shifted {
    pub(super) value: F80,
    pub(super) raised: Exceptions,
    pub(super) up: bool,
}

/// # 契約
/// - 拒む: なし
/// - 後: `rounded` が大きすぎて制御語 `control` が上位桁あふれを隠していないか、小さすぎて下位桁あふれを隠していないとき、指数をずらした値と、例外 (上位桁あふれか下位桁あふれ、ずらした値の丸めが不正確なら不正確、ほかの例外はそのまま) と切り上げ。それ以外は `None` @test(x87_unmasked_exceptions_match_the_real_cpu)
///
/// 篩型で絞らない: 制御語は生のビットの並びで、戻り値は例外と値の入れ物 (添字・長さは無い)
#[flux_rs::spec(fn(Rounded, u16) -> Option<Shifted>)]
pub(super) fn wrapped(rounded: Rounded, control: u16) -> Option<Shifted> {
    let wrapped = rounded.wrapped?;
    let range = if rounded.raised.contains(Exceptions::OVERFLOW) { Exceptions::OVERFLOW } else { Exceptions::UNDERFLOW };
    if control & range.bits() != 0 {
        return None;
    }
    let kept = rounded.raised.bits() & !(RANGE | Exceptions::PRECISION.bits());
    let inexact = if wrapped.inexact { Exceptions::PRECISION } else { Exceptions::NONE };
    Some(Shifted { value: wrapped.value, raised: Exceptions::from_bits(kept).with(range).with(inexact), up: wrapped.up })
}

/// # 契約
/// - 拒む: なし
/// - 後: 命令 `op` のメモリの相手 (例外を起こしうる命令の読み書きするメモリ)。無ければ `None` @test(x87_unmasked_exceptions_match_the_real_cpu)
pub(crate) const fn memory(op: X87) -> Option<MemRef> {
    let operand = match op {
        X87::Load(operand) | X87::Store { dst: operand, .. } | X87::Arith { src: operand, .. } | X87::Compare { src: operand, .. } => operand,
        X87::Constant(_)
        | X87::StorePopQuiet(_)
        | X87::ArithTo { .. }
        | X87::CompareFlags { .. }
        | X87::Test
        | X87::Examine
        | X87::Unary(_)
        | X87::Trig(_)
        | X87::Math(_)
        | X87::Scale
        | X87::Extract
        | X87::Remainder { .. }
        | X87::Exchange(_)
        | X87::Free { .. }
        | X87::IncrementTop
        | X87::DecrementTop
        | X87::MoveIf { .. }
        | X87::StoreStatus(_)
        | X87::StoreControl(_)
        | X87::LoadControl(_)
        | X87::StoreEnv(..)
        | X87::LoadEnv(..)
        | X87::Save(..)
        | X87::Restore(..)
        | X87::Init
        | X87::ClearExceptions
        | X87::Wait
        | X87::Nop
        | X87::Legacy => return None,
    };
    match operand {
        Operand::St(_) => None,
        Operand::Real(mem, _) | Operand::Int(mem, _) | Operand::Bcd(mem) => Some(mem),
    }
}

impl<B: Bus> Ctx<'_, B> {
    /// FOP の値: 命令の x87 の番号 (D8 から DF) の下位 3 ビットと ModRM の 11 ビット。
    ///
    /// # 契約
    /// - 後: 命令の先頭から前置きを飛ばした x87 の番号の下位 3 ビット × 256 + 次のバイト (11 ビット)。読めなければ 0 @test(x87_unmasked_exceptions_match_the_real_cpu)
    /// - 変える: self.bus
    #[flux_rs::spec(fn(&mut Self) -> u16{v: v < 2048})]
    fn opcode(&mut self) -> u16 {
        let mut bytes = [0u8; 15];
        if self.bus.fetch(self.old.eip, &mut bytes).is_err() {
            return 0;
        }
        let mut rest = bytes.iter().skip_while(|&&byte| !(0xD8..=0xDF).contains(&byte));
        match (rest.next(), rest.next()) {
            // `& 7` は `% 8`、`<< 8` は `× 256`、下位 8 ビットが 0 の数との `|` は `+` と同じ
            // (剰余と掛け算なら篩型の検査器が範囲を追える)。
            (Some(&opcode), Some(&modrm)) => crate::u8_to_u16(opcode % 8) * 256 + crate::u8_to_u16(modrm),
            (Some(_) | None, _) => 0,
        }
    }

    /// # 契約
    /// - 前: `raised` は命令 `op` が起こした例外で、制御語が隠していないものがある @caller
    /// - 後: 計算の前の例外 (読み込みの非正規化数の相手だけのときを除く) なら、例外を計算の前のもの (と SF) だけにし、隠したときに C1 を書き SF が無ければ C1 = 0 にする。計算の前の例外か、メモリへ書く命令の上位桁あふれ・下位桁あふれなら (後者は不正確を除き C1 = 0)、写しを命令の前へ戻し (FIP と、比べる命令の C0・C2・C3 は残し、剰余と三角関数は C2 = 0。EFLAGS は計算したとおり)、書き込みを捨てる。FOP とメモリの相手の FDP を書く @test(x87_unmasked_exceptions_match_the_real_cpu)
    /// - 変える: raised.c1, raised.flags, self.bus, self.fpu
    pub(super) fn unmasked(&mut self, op: X87, raised: &mut Raised, done: Done) -> Done {
        let unmasked = raised.flags & !raised.control & EXCEPTIONS;
        // 読み込み (FLD) の非正規化数の相手だけは、読んで積む (実機で確かめた)。
        let loads = matches!(op, X87::Load(_)) && unmasked & BEFORE == Exceptions::DENORMAL.bits();
        let before = unmasked & BEFORE != 0 && !loads;
        if before {
            // 計算をしないので、計算の中の例外 (不正確など) は起きない (実機で確かめた)。
            raised.flags &= BEFORE | STACK_FAULT;
            // 隠したときに C1 を書く命令は、C1 = 0 にする (切り上げは起きない。スタックの誤りの C1 はそのまま)。
            // C1 を書かない命令 (FCOMI など) は変えない (実機で確かめた)。
            if raised.c1.is_some() && raised.flags & STACK_FAULT == 0 {
                raised.c1 = Some(false);
            }
        }
        let refused = !before && unmasked & RANGE != 0 && done.store.is_some();
        if refused {
            // メモリへは書かないので、丸めの不正確は起きない (実機で確かめた)。
            raised.flags &= !Exceptions::PRECISION.bits();
            if raised.c1.is_some() && raised.flags & STACK_FAULT == 0 {
                raised.c1 = Some(false);
            }
        }
        let discard = before || refused;
        let done = if discard {
            let computed = *self.fpu();
            let mut fpu = self.old.fpu;
            fpu.last_ip = computed.last_ip;
            // 比べる命令の条件の符号 (C0・C2・C3) は、計算したとおりに書く (実機で確かめた。剰余などは変えない)。
            if matches!(op, X87::Compare { .. } | X87::Test) {
                fpu.set_status_bits(CONDITION, computed.status());
            }
            // 剰余と三角関数は、隠したときの無効な演算と同じく C2 = 0 (終わった・範囲の中) にする (実機で確かめた)。
            if matches!(op, X87::Remainder { .. } | X87::Trig(_)) {
                fpu.set_status_bits(C2, 0);
            }
            *self.fpu = Some(fpu);
            Done { store: None, ..done }
        } else {
            done
        };
        let opcode = self.opcode();
        let data = memory(op).map(|mem| offset_of(&self.old.regs, mem));
        let fpu = self.fpu();
        fpu.last_opcode = opcode;
        if let Some(data) = data {
            fpu.last_data = data;
        }
        done
    }
}
