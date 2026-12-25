//! 住所の文字列の規則を Windows 実機の格子 (guest/netaddr.golden) の全ての行と照らす。

use super::{dotted, parsed, thread_exited};
use crate::win::kernel32::{Kernel32, heap};
use crate::win::threads::some_threads;
use crate::win::ws2_32::Ws2_32;

/// 格子の字の書き方 (空白は `_`、`%<16 進 2 桁>`) を戻す。
fn decode(text: &str) -> Vec<u8> {
    let mut units = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((&unit, after)) = rest.split_first() {
        rest = after;
        units.push(match unit {
            b'_' => b' ',
            b'%' => {
                let (digits, after) = rest.split_at(2);
                rest = after;
                u8::from_str_radix(core::str::from_utf8(digits).unwrap(), 16).unwrap()
            }
            other => other,
        });
    }
    units
}

/// 格子 (`g`) と手で選んだ文字列 (`e`) の全ての行で、規則は Windows の答えと同じ。続く空白の一覧も同じ。
#[test]
fn addresses_match_the_windows_grid() {
    let golden = include_str!("../../../../../../guest/netaddr.golden");
    let mut grid = 0usize;
    let mut chosen = 0usize;
    for line in golden.lines() {
        let Some((label, rest)) = line.split_once('=') else { continue };
        let Some(number) = label.strip_prefix(['g', 'e']) else { continue };
        if number.parse::<u32>().is_err() {
            continue;
        }
        let (text, answer) = rest.rsplit_once(' ').unwrap();
        let expected = u32::from_str_radix(answer, 16).unwrap();
        assert_eq!(parsed(&decode(text)).map_or(u32::MAX, u32::swap_bytes), expected, "{line}");
        if label.starts_with('g') { grid += 1 } else { chosen += 1 }
    }
    assert_eq!(grid, 2801, "長さ 0 から 4 の 7 つの字の全ての文字列");
    assert!(chosen > 70, "手で選んだ文字列の行が {chosen}");
    let measured = golden.lines().find_map(|line| line.strip_prefix("space.after=")).unwrap();
    let measured: Vec<u8> = measured.split_whitespace().map(|unit| u8::from_str_radix(unit, 16).unwrap()).collect();
    let after: Vec<u8> = (1..=u8::MAX).filter(|unit| parsed(&[b"1.2.3.4".as_slice(), &[*unit]].concat()) == Some(0x0102_0304)).collect();
    assert_eq!(after, measured);
}

/// 四つの位置のそれぞれで、全てのバイトの書いた文字列は元の住所に読み戻せる。
#[test]
fn every_octet_reads_back() {
    for at in 0..4 {
        for octet in 0..=u8::MAX {
            let mut bytes = [10, 200, 0, 99];
            bytes[at] = octet;
            let text = dotted(u32::from_le_bytes(bytes));
            let (end, text) = text.split_last().unwrap();
            assert_eq!(*end, 0);
            assert!(text.len() <= 15);
            assert_eq!(parsed(text), Some(u32::from_be_bytes(bytes)));
        }
    }
}

/// 終わったスレッドの入れ物だけがヒープへ返り、他のスレッドの入れ物は残る。前にゲストが解放した入れ物は、忘れるだけ。
#[test]
fn an_ended_thread_gives_its_text_back() {
    let [ended, freed, other] = some_threads();
    let mut ws2 = Ws2_32::default();
    let mut kernel32 = Kernel32::default();
    heap::one_process_block(&mut kernel32, 0x1000, 16);
    heap::one_process_block(&mut kernel32, 0x3000, 16);
    ws2.texts.extend([(ended, 0x1000), (freed, 0x2000), (other, 0x3000)]);
    thread_exited(&mut ws2, &mut kernel32, ended);
    thread_exited(&mut ws2, &mut kernel32, freed);
    thread_exited(&mut ws2, &mut kernel32, ended);
    assert_eq!(ws2.texts.into_iter().collect::<Vec<_>>(), [(other, 0x3000)]);
    assert_eq!([0x1000, 0x2000, 0x3000].map(|start| heap::free_process_block(&mut kernel32, start)), [false, false, true]);
}
