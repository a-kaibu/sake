//! 逆アセンブルの部品の、有界の証明 (Kani)。

use super::code::Code;
use super::instruction::nibble;
use super::{Look, Style};

/// 任意の語: 下の 4 ビットの 2 の補数の値で、上のビットは効かない。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_nibbles() {
    let bits: u32 = kani::any();
    let value = nibble(bits);
    assert!((-8..=7).contains(&value) && value.cast_unsigned() & 0xF == bits & 0xF);
}

/// 3 語の任意の並びと任意の長さ: 語は順に読め、終わりを越える数は拒んで並びを変えない。
#[kani::proof]
#[kani::unwind(5)]
fn d3dcompiler_words() {
    let words: [u32; 3] = kani::any();
    let mut code = Code::new(&words);
    let count: u32 = kani::any();
    let ahead = code.after(count);
    assert_eq!(ahead.is_err(), count > 3);
    if let Ok(mut ahead) = ahead {
        assert_eq!(ahead.read(), count);
        assert_eq!(ahead.next().ok(), words.get(usize::try_from(count).unwrap()).copied());
    }
    for (number, word) in words.into_iter().enumerate() {
        assert_eq!(usize::try_from(code.read()).unwrap(), number);
        assert_eq!(code.next().ok(), Some(word));
    }
    assert!(code.next().is_err() && code.read() == 3);
}

/// 任意の旗: 知っている 7 つの旗の組だけを受け、書き方はそのビットのとおり。
#[kani::proof]
#[kani::unwind(6)]
fn d3dcompiler_looks() {
    let flags: u32 = kani::any();
    let look = Look::of(flags);
    assert_eq!(look.is_none(), flags & 0xFFFF_FF08 != 0);
    if let Some(look) = look {
        for (style, bit) in [(Style::Colored, 0), (Style::Numbered, 2), (Style::Placed, 5), (Style::Bare, 6), (Style::Hex, 7)] {
            assert_eq!(look.has(style), flags >> bit & 1 != 0);
        }
    }
}
