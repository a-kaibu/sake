//! 標準入力は、届いた順に、頼んだ長さまで渡す。

use proptest::prelude::*;
use sake_mac::input::Input as _;
use sake_x64::{Cpu, Reg};

use crate::guest::{Guest, OUT, Parts};

/// 標準入力は、頼んだ長さまで、届いた順に渡す。終わりなら 0。
#[test]
fn standard_input_is_read_in_order() {
    let mut guest = Guest::new();
    assert_eq!(guest.call(3, &[0, OUT, 0]), Ok(Ok((0, 0))));
    assert_eq!(guest.call(3, &[0, OUT, 4]), Ok(Ok((4, 0))));
    assert_eq!(guest.get(OUT, 5), b"abcd\0");
    // 写しても同じ標準入力
    assert_eq!(guest.call(41, &[0]), Ok(Ok((3, 0))));
    assert_eq!(guest.call(3, &[3, OUT, 16]), Ok(Ok((2, 0))));
    assert_eq!(guest.get(OUT, 2), b"ef");
    assert_eq!(guest.call(3, &[0, OUT, 16]), Ok(Ok((0, 0))));
    // 書けない番地は、何も読まずに EFAULT
    let mut guest = Guest::new();
    assert_eq!(guest.call(3, &[0, 1, 4]), Ok(Err(14)));
    assert_eq!(guest.call(3, &[0, OUT, 2]), Ok(Ok((2, 0))));
    // 書くだけの口は読めない
    assert_eq!(guest.call(3, &[1, OUT, 4]), Ok(Err(9)));
}

/// 何も届いていない標準入力の読み出しは、レジスタもメモリも変えずに待てと答える。届けば同じ呼び出しで読める。
#[test]
fn a_read_of_nothing_yet_changes_nothing() {
    let mut guest = Guest::new();
    guest.input = Parts::new(&[b"", b"xy"]);
    let mut cpu = Cpu::new(0x1000);
    for (reg, value) in [(Reg::Rax, (2 << 24) + 3), (Reg::Rdi, 0), (Reg::Rsi, OUT), (Reg::Rdx, 5)] {
        cpu.set_reg(reg, value);
    }
    let before = cpu;
    assert_eq!(guest.once(&mut cpu), Ok(sake_mac::calls::Outcome::Wait));
    assert_eq!(cpu, before);
    assert_eq!(guest.get(OUT, 2), [0, 0]);
    guest.input.wait(None).unwrap();
    assert_eq!(guest.once(&mut cpu), Ok(sake_mac::calls::Outcome::Continue));
    assert_eq!(cpu.reg(Reg::Rax), 2);
    assert_eq!(guest.get(OUT, 2), b"xy");
}

/// 性質の試験で読ませる中身。
const TEXT: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どこで分かれて届いても、どの長さで読んでも、途中で触れられない番地へ読んでも、読めた並びは送った中身で、終わりの後は 0。
    #[test]
    fn standard_input_survives_any_arrival(cuts in prop::collection::vec(0..TEXT.len(), 0..8), reads in prop::collection::vec((0_u64..20, prop::bool::weighted(0.2)), 0..40)) {
        let mut ends = cuts;
        ends.extend([0, TEXT.len()]);
        ends.sort_unstable();
        ends.dedup();
        let parts: Vec<&[u8]> = ends.windows(2).filter_map(|pair| TEXT.get(pair[0]..pair[1])).collect();
        let mut guest = Guest::new();
        guest.input = Parts::new(&parts);
        let (mut got, mut next) = (Vec::new(), parts.iter().copied());
        let mut waiting: &[u8] = &[];
        for (size, bad) in reads.into_iter().chain(std::iter::repeat_n((7, false), TEXT.len().saturating_add(2))) {
            if size > 0 && waiting.is_empty() {
                waiting = next.next().unwrap_or_default();
            }
            let taken = waiting.len().min(usize::try_from(size).unwrap());
            let answer = guest.call(3, &[0, if bad { 0x10 } else { OUT }, size]).unwrap();
            if bad && taken > 0 {
                prop_assert_eq!(answer, Err(14));
                continue;
            }
            let (count, _) = answer.unwrap();
            prop_assert_eq!(usize::try_from(count).unwrap(), taken);
            let bytes = if taken == 0 { Vec::new() } else { guest.get(OUT, taken) };
            got.extend(bytes);
            waiting = waiting.get(taken..).unwrap_or_default();
        }
        prop_assert_eq!(got.as_slice(), TEXT);
        prop_assert_eq!(guest.call(3, &[0, OUT, 1]), Ok(Ok((0, 0))));
    }
}
