//! Base64 の書き方が読み方で元に戻ること。Windows 実機との照合は guest/crypt*.c の縦断試験。

use super::{Alphabet, read, written};

/// 0 から 200 バイトの全ての長さで、どちらの字と行の終わりでも、書いた文字列は元のバイトに読み戻る。
#[test]
fn every_length_reads_back() {
    let data: Vec<u8> = (0..200u16).map(|at| u8::try_from(at * 37 % 256).unwrap()).collect();
    for len in 0..=data.len() {
        for alphabet in [Alphabet::Standard, Alphabet::Url] {
            for eol in [b"\r\n".as_slice(), b"\n", b""] {
                let text = written(&data[..len], alphabet, eol);
                assert_eq!(read(&text, alphabet, false).as_deref(), Some(&data[..len]), "{alphabet:?} {len}");
                assert_eq!(read(&text, alphabet, true).as_deref(), Some(&data[..len]), "{alphabet:?} {len} STRICT");
            }
        }
    }
}
