//! トラップと、状態の記憶に書くその種類と値の番号。

use sake_cpu::inst::Trap;

use super::{divide_code, divide_from};

/// 割り算の誤りのトラップの種類。値は [`divide_code`] の番号。
pub const DIVIDE_KIND: i32 = 0;

/// 状態の記憶に書く、トラップの種類と付随の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrapCode {
    /// 種類の番号。
    pub kind: i32,
    /// 付随の値。
    pub value: i32,
}

/// トラップの種類と付随の値。
///
/// # 契約
/// - 後: トラップの (種類, 付随の値)。割り算の誤りは (DIVIDE_KIND, divide_code)、割り込みは (6, 番号)、#MF は (8, 待つ例外の 7 ビット)、#XM は (9, 起きた例外の 6 ビット)、#GP は (10, 0) @test(every_trap_round_trips_through_its_code)
#[must_use]
pub fn trap_code(trap: Trap) -> TrapCode {
    let (kind, value) = match trap {
        Trap::DivideError(error) => (DIVIDE_KIND, divide_code(Err(error))),
        Trap::InvalidOpcode => (1, 0),
        Trap::Privileged => (2, 0),
        Trap::TooLong => (3, 0),
        Trap::Breakpoint => (4, 0),
        Trap::Overflow => (5, 0),
        Trap::Interrupt(vector) => (6, i32::from(vector)),
        Trap::SingleStep => (7, 0),
        Trap::FloatError(pending) => (8, i32::from(pending.bits())),
        Trap::SimdError(raised) => (9, i32::from(raised.bits())),
        Trap::Protection => (10, 0),
        Trap::Int1 => (11, 0),
    };
    TrapCode { kind, value }
}

/// トラップの種類と付随の値から戻す。
///
/// # 契約
/// - 拒む: 知らない種類、割り算の成功の値、8 ビットに収まらない割り込みの番号なら `None`
/// - 後: 種類 `kind` と値 `value` のトラップ (trap_code の逆) @test(every_trap_round_trips_through_its_code)
#[must_use]
pub fn trap_from(TrapCode { kind, value }: TrapCode) -> Option<Trap> {
    Some(match kind {
        DIVIDE_KIND => match divide_from(value)? {
            Ok(()) => return None,
            Err(error) => Trap::DivideError(error),
        },
        1 => Trap::InvalidOpcode,
        2 => Trap::Privileged,
        3 => Trap::TooLong,
        4 => Trap::Breakpoint,
        5 => Trap::Overflow,
        6 => Trap::Interrupt(u8::try_from(value).ok()?),
        7 => Trap::SingleStep,
        8 => Trap::FloatError(sake_cpu::fpu::FloatPending::from_bits(u8::try_from(value).ok()?)),
        9 => Trap::SimdError(sake_cpu::f80::Exceptions::from_bits(u16::try_from(value).ok()?)),
        10 => Trap::Protection,
        11 => Trap::Int1,
        _ => return None,
    })
}
