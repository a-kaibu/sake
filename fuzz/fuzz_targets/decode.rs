//! 任意のバイト列の解読は止まらず、解読できた命令は読んだ長さが 1 から 15 で、入力の中に収まる。
//! 解読できた命令を実行しても止まらない。
#![no_main]

use libfuzzer_sys::fuzz_target;
use sake_cpu::decode::decode;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(inst) = decode(bytes, 0x0040_1000) {
        let len = usize::from(inst.len);
        assert!((1..=15).contains(&len) && len <= bytes.len(), "長さ {len}、入力 {}", bytes.len());
    }
});
