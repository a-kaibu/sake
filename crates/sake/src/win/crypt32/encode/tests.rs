//! 書いた文字列が、同じ書式の読み方で元に戻ること。Windows 実機との照合は guest/crypt*.c の縦断試験。

use super::{Form, pieces, style};
use crate::win::crypt32::hex::{read_columns, read_plain};

/// 0 でない 70 バイトまでの全ての長さで、行の終わりのある十六進の書式は、同じ書式の読み方で元のバイトに戻る。
#[test]
fn every_layout_reads_back() {
    let data: Vec<u8> = (0..70u16).map(|at| u8::try_from(at * 37 % 256).unwrap()).collect();
    for len in 1..=data.len() {
        for flags in [4, 5, 0xA, 0xB, 0xC] {
            for eol in [0, super::NO_CR] {
                let style = style(flags | eol).unwrap();
                let text = pieces(&data[..len], style).text;
                let read = if let Form::Hex(columns) = style.form
                    && (columns.address || columns.units)
                {
                    read_columns(&text, columns)
                } else {
                    read_plain(&text)
                };
                assert!(read.whole, "{flags:x} {len}");
                assert_eq!(read.bytes, &data[..len], "{flags:x} {len}");
            }
        }
    }
}
