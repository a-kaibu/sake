//! MIDI ファイルの読み取りの Kani の証明。

use super::{Cursor, Division, Unread, data_len};

/// division のどの 16 ビットの値でも、一つの刻みの長さは 0 で割らずに決まるか、測っていない形として止まる。
#[kani::proof]
#[kani::unwind(1)]
fn midi_division_reads_every_word() {
    let raw: u16 = kani::any();
    let [high, low] = raw.to_be_bytes();
    match Division::of(raw) {
        Ok(Division::Quarter(parts)) => assert!(raw < 0x8000 && parts == u32::from(raw) && parts > 0),
        Ok(Division::Second(rate)) => {
            let frames = 256 - u32::from(high);
            assert!(raw >= 0x8000 && rate > 0);
            assert_eq!(rate, u32::from(low) * if frames == 29 { 30 } else { frames });
        }
        Err(refused) => {
            assert!(matches!(refused, Unread::Unmeasured(_)));
            assert!(raw == 0 || low == 0 || !matches!(256 - u32::from(high), 20 | 24 | 25 | 29 | 30));
        }
    }
}

/// どの 5 バイトの並びでも、可変長の数は 7 ビットずつの値で、読んだ分だけ進む。
#[kani::proof]
#[kani::unwind(6)]
fn midi_variable_numbers() {
    let bytes: [u8; 5] = kani::any();
    let mut cursor = Cursor { rest: &bytes };
    let used = bytes.iter().position(|byte| *byte < 0x80);
    match cursor.number() {
        Ok(value) => {
            let Some(last) = used else { panic!("終わりの無い数") };
            assert!(last < 4 && cursor.rest.len() == 4 - last);
            let mut expected = 0_u32;
            for byte in &bytes[..=last] {
                expected = expected << 7 | u32::from(byte & 0x7F);
            }
            assert_eq!(value, expected);
        }
        Err(refused) => assert!(refused == Unread::Broken && used.is_none_or(|last| last == 4)),
    }
}

/// データの長さは、プログラムの切り替え (0xC) とチャンネルの圧力 (0xD) だけが 1。
#[kani::proof]
#[kani::unwind(1)]
fn midi_data_lengths() {
    let status: u8 = kani::any();
    assert_eq!(data_len(status), if status >> 4 == 0xC || status >> 4 == 0xD { 1 } else { 2 });
}
