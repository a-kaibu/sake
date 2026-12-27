//! 語の符号化と、書いた印の追い方。文の読み方は範囲外 (guest/asmps10.golden)。

use super::check::{Written, bit};
use super::operand::{Bank, Channels, Register, destination, Taken, reads, source};

/// 任意の種類の、範囲の中の登録。
fn any_register() -> Register {
    let bank = match kani::any::<u8>() & 3 {
        0 => Bank::Temporary,
        1 => Bank::Color,
        2 => Bank::Constant,
        _ => Bank::Texture,
    };
    let number: u8 = kani::any();
    kani::assume(number < bank.count());
    Register { bank, number }
}

/// 任意の印。
fn any_channels() -> Channels {
    Channels(kani::any::<u8>() & 15)
}

/// 全ての登録と印: 語から番号・種類・印がそのまま戻り、書き先と読み元の語は最上位のビットを持つ。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_register_words() {
    let register = any_register();
    let mask = any_channels();
    let kind = match register.bank {
        Bank::Temporary => 0,
        Bank::Color => 1,
        Bank::Constant => 2,
        Bank::Texture => 3,
    };
    let word = destination(register, mask);
    assert_eq!((word >> 31, word >> 28 & 7, word >> 16 & 0xFFF, word & 0xFFFF), (1, kind, u32::from(mask.0), u32::from(register.number)));
    let alpha: bool = kani::any();
    let word = source(register, alpha);
    assert_eq!((word >> 31, word >> 28 & 7, word & 0xFFFF), (1, kind, u32::from(register.number)));
    assert_eq!(word >> 16 & 0xFFF, if alpha { 0xFF } else { 0xE4 });
}

/// 読む印は空でなく、選んだ透明度・内積の色・書く印のどれか。
#[kani::proof]
#[kani::unwind(1)]
fn d3dx_reads_of_a_source() {
    let target = any_channels();
    let (alpha, product): (bool, bool) = (kani::any(), kani::any());
    let read = reads(target, Taken { alpha, product });
    assert_eq!(read.0, if alpha { 8 } else if product { 7 } else { target.0 });
    let other = any_channels();
    assert_eq!(read.without(other).0 | (read.0 & other.0), read.0);
    assert_eq!(read.without(other).0 & other.0, 0);
}

/// 任意の三つの書き込みの後の一時登録の印は、書いた印の和で、書いていない登録には移らない。
#[kani::proof]
#[kani::unwind(4)]
fn d3dx_written_registers() {
    let mut written = Written::NOTHING;
    let watched = any_register();
    let mut expected = match watched.bank {
        Bank::Color | Bank::Constant => 15,
        Bank::Texture | Bank::Temporary => 0,
    };
    for _ in 0..3 {
        let target = any_register();
        let mask = any_channels();
        let accepted = matches!(written.write(target, mask), Ok(None));
        assert_eq!(accepted, target.bank == Bank::Temporary);
        if accepted && target == watched {
            expected |= mask.0;
        }
        assert_eq!(written.holds(watched).0, expected);
    }
    let number: u8 = kani::any();
    assert_eq!(bit(number).count_ones(), u32::from(number < 8));
}
