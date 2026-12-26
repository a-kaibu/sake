//! 自前の libSystem の文字列とメモリの関数を、参照実行器で動かし、素直な Rust の書き方と比べる。

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/runs.rs"]
mod runs;

#[cfg(test)]
mod strings {
    use proptest::prelude::*;
    use sake_mac::end::{End, Signal};
    use sake_testkit::mac::{DYNAMIC_CODE, DYNAMIC_SLOTS, Slot, dynamic};

    use crate::common::hex;
    use crate::runs;

    /// 関数が触れるバッファの長さ。
    const SIZE: usize = 64;

    /// 調べる呼び出し。位置はバッファの中。
    #[derive(Clone, Copy, Debug)]
    enum Call {
        Copy { to: usize, from: usize, length: usize },
        Move { to: usize, from: usize, length: usize },
        Set { to: usize, byte: u8, length: usize },
        Zero { to: usize, length: usize },
        Compare { a: usize, b: usize, length: usize },
        Length { at: usize },
        CompareText { a: usize, b: usize },
        CompareTexts { a: usize, b: usize, length: usize },
        Find { at: usize, byte: u8 },
        CopyText { to: usize, from: usize },
        CopyTexts { to: usize, from: usize, length: usize },
        FindLast { at: usize, byte: u8 },
        /// `needle` は `"` から長さ `length` の文字列の写し。
        Text { at: usize, needle: usize },
        Span { at: usize, accept: usize },
        FindByte { at: usize, byte: u8, length: usize },
        FindBytes { at: usize, length: usize, needle: usize, size: usize },
        Pattern { to: usize, from: usize, length: usize },
        /// `__memcpy_chk` など。`room` が行き先の大きさ。
        Checked { move_it: bool, to: usize, length: usize, room: usize },
    }

    fn name(call: Call) -> &'static str {
        match call {
            Call::Copy { .. } => "_memcpy",
            Call::Move { .. } => "_memmove",
            Call::Set { .. } => "_memset",
            Call::Zero { .. } => "___bzero",
            Call::Compare { .. } => "_memcmp",
            Call::Length { .. } => "_strlen",
            Call::CompareText { .. } => "_strcmp",
            Call::CompareTexts { .. } => "_strncmp",
            Call::Find { .. } => "_strchr",
            Call::CopyText { .. } => "_strcpy",
            Call::CopyTexts { .. } => "_strncpy",
            Call::FindLast { .. } => "_strrchr",
            Call::Text { .. } => "_strstr",
            Call::Span { .. } => "_strspn",
            Call::FindByte { .. } => "_memchr",
            Call::FindBytes { .. } => "_memmem",
            Call::Pattern { .. } => "_memset_pattern16",
            Call::Checked { move_it: false, .. } => "___memcpy_chk",
            Call::Checked { move_it: true, .. } => "___memmove_chk",
        }
    }

    /// `main` の中の一つの呼び出し。
    struct Main(Vec<u8>);

    impl Main {
        fn put(&mut self, bytes: &[u8]) {
            self.0.extend_from_slice(bytes);
        }

        fn at_slot(&mut self, before: &[u8], slot: u64) {
            self.put(before);
            let next = DYNAMIC_CODE.saturating_add(u64::try_from(self.0.len()).unwrap()).saturating_add(4);
            let distance = u32::try_from(DYNAMIC_SLOTS.saturating_add(slot.saturating_mul(8)).saturating_sub(next)).unwrap();
            self.put(&distance.to_le_bytes());
        }

        /// `lea <reg>, [rsp+16+at]`。`reg` は ModRM の番号。
        fn buffer(&mut self, reg: u8, at: usize) {
            let offset = u8::try_from(at.saturating_add(16)).unwrap();
            self.put(&[0x48, 0x8D, 0x44 | reg << 3, 0x24, offset]);
        }

        /// `mov <reg>, value` (32 ビット)。
        fn number(&mut self, reg: u8, value: usize) {
            self.put(&[0xB8 | reg]);
            self.put(&u32::try_from(value).unwrap().to_le_bytes());
        }
    }

    const RCX: u8 = 1;
    const RDX: u8 = 2;
    const RSI: u8 = 6;
    const RDI: u8 = 7;

    /// バッファを `text` で満たし、`call` を呼び、戻り値 8 バイト、戻った後の方向の旗 8 バイト (0 のはず)、バッファを書くファイル。番地を返す関数の
    /// 戻り値は、バッファの先頭からの距離に 1 を足した数にする (0 は NULL のまま)。
    fn program(call: Call, text: &[u8; SIZE]) -> Vec<u8> {
        let mut main = Main(Vec::new());
        // sub rsp, 264
        main.put(&[0x48, 0x81, 0xEC, 0x08, 0x01, 0x00, 0x00]);
        main.buffer(RDI, 0);
        main.at_slot(&[0x48, 0x8B, 0x35], 2); // mov rsi, [the text]
        main.number(RDX, SIZE);
        main.at_slot(&[0xFF, 0x15], 0); // memcpy
        let mut pointer = false;
        match call {
            Call::Copy { to, from, length } | Call::Move { to, from, length } => {
                main.buffer(RDI, to);
                main.buffer(RSI, from);
                main.number(RDX, length);
                pointer = true;
            }
            Call::Set { to, byte, length } => {
                main.buffer(RDI, to);
                main.number(RSI, usize::from(byte));
                main.number(RDX, length);
                pointer = true;
            }
            Call::Zero { to, length } => {
                main.buffer(RDI, to);
                main.number(RSI, length);
            }
            Call::Compare { a, b, length } | Call::CompareTexts { a, b, length } => {
                main.buffer(RDI, a);
                main.buffer(RSI, b);
                main.number(RDX, length);
            }
            Call::Length { at } => main.buffer(RDI, at),
            Call::CompareText { a, b } => {
                main.buffer(RDI, a);
                main.buffer(RSI, b);
            }
            Call::Find { at, byte } | Call::FindLast { at, byte } => {
                main.buffer(RDI, at);
                main.number(RSI, usize::from(byte));
                pointer = true;
            }
            Call::CopyText { to, from } => {
                main.buffer(RDI, to);
                main.buffer(RSI, from);
                pointer = true;
            }
            Call::CopyTexts { to, from, length } | Call::Pattern { to, from, length } => {
                main.buffer(RDI, to);
                main.buffer(RSI, from);
                main.number(RDX, length);
                pointer = matches!(call, Call::CopyTexts { .. });
            }
            Call::Text { at, needle } => {
                main.buffer(RDI, at);
                main.buffer(RSI, needle);
                pointer = true;
            }
            Call::Span { at, accept } => {
                main.buffer(RDI, at);
                main.buffer(RSI, accept);
            }
            Call::FindByte { at, byte, length } => {
                main.buffer(RDI, at);
                main.number(RSI, usize::from(byte));
                main.number(RDX, length);
                pointer = true;
            }
            Call::FindBytes { at, length, needle, size } => {
                main.buffer(RDI, at);
                main.number(RSI, length);
                main.buffer(RDX, needle);
                main.number(RCX, size);
                pointer = true;
            }
            Call::Checked { to, length, room, .. } => {
                main.buffer(RDI, to);
                main.buffer(RSI, 32);
                main.number(RDX, length);
                main.number(RCX, room);
                pointer = true;
            }
        }
        main.at_slot(&[0xFF, 0x15], 1);
        // (bzero と memset_pattern16 は何も返さない)
        if matches!(call, Call::Zero { .. } | Call::Pattern { .. }) {
            main.put(&[0x31, 0xC0]);
        }
        if pointer {
            // test rax, rax; je +11; lea rcx, [rsp+16]; sub rax, rcx; inc rax
            main.put(&[0x48, 0x85, 0xC0, 0x74, 0x0B, 0x48, 0x8D, 0x4C, 0x24, 0x10, 0x48, 0x29, 0xC8, 0x48, 0xFF, 0xC0]);
        }
        // mov [rsp], rax; pushfq; pop rax; and eax, 0x400 (方向の旗); mov [rsp+8], rax
        main.put(&[0x48, 0x89, 0x04, 0x24, 0x9C, 0x58, 0x25, 0x00, 0x04, 0x00, 0x00, 0x48, 0x89, 0x44, 0x24, 0x08]);
        // write(1, rsp, 80); add rsp, 264; xor eax, eax; ret
        main.number(RDI, 1);
        main.put(&[0x48, 0x89, 0xE6]);
        main.number(RDX, SIZE.saturating_add(16));
        main.at_slot(&[0xFF, 0x15], 3);
        main.put(&[0x48, 0x81, 0xC4, 0x08, 0x01, 0x00, 0x00, 0x31, 0xC0, 0xC3]);
        let data = DYNAMIC_CODE.saturating_add(u64::try_from(main.0.len()).unwrap());
        main.put(text);
        dynamic(&main.0, &[Slot::Import("_memcpy"), Slot::Import(name(call)), Slot::Own(data), Slot::Import("_write")]).unwrap()
    }

    fn execute(call: Call, text: &[u8; SIZE]) -> (End, String) {
        let (end, out) = runs::execute(&program(call, text), b"/private/tmp/a", &[b"a"], &[]);
        (end, hex(&out))
    }

    /// `at` からの、0 の手前まで。
    fn string(buffer: &[u8], at: usize) -> &[u8] {
        let rest = buffer.get(at..).unwrap();
        rest.split(|byte| *byte == 0).next().unwrap()
    }

    /// 初めに違うバイトの差。
    fn difference(a: impl Iterator<Item = u8>, b: impl Iterator<Item = u8>) -> u32 {
        a.zip(b).find(|(a, b)| a != b).map_or(0, |(a, b)| i32::from(a).wrapping_sub(i32::from(b)).cast_unsigned())
    }

    /// 戻り値 (上の半分は 0) と、呼んだ後のバッファ。
    fn model(call: Call, text: &[u8; SIZE]) -> (u64, [u8; SIZE]) {
        let mut buffer = *text;
        let place = |at: usize| u64::try_from(at).unwrap().saturating_add(1);
        let value = match call {
            Call::Copy { to, from, length } | Call::Move { to, from, length } => {
                buffer.copy_within(from..from.saturating_add(length), to);
                place(to)
            }
            Call::Set { to, byte, length } => {
                buffer.get_mut(to..to.saturating_add(length)).unwrap().fill(byte);
                place(to)
            }
            Call::Zero { to, length } => {
                buffer.get_mut(to..to.saturating_add(length)).unwrap().fill(0);
                0
            }
            Call::Compare { a, b, length } => {
                let of = |at: usize| text.iter().copied().skip(at).take(length);
                u64::from(difference(of(a), of(b)))
            }
            Call::Length { at } => u64::try_from(string(text, at).len()).unwrap(),
            Call::CompareText { a, b } => {
                let of = |at: usize| string(text, at).iter().copied().chain([0]);
                u64::from(difference(of(a), of(b)))
            }
            Call::CompareTexts { a, b, length } => {
                let of = |at: usize| string(text, at).iter().copied().chain([0]).take(length);
                u64::from(difference(of(a), of(b)))
            }
            Call::Find { at, byte } => {
                let found = string(text, at).iter().copied().chain([0]).position(|each| each == byte);
                found.map_or(0, |offset| place(at.saturating_add(offset)))
            }
            Call::CopyText { to, from } => {
                let copied: Vec<u8> = string(text, from).iter().copied().chain([0]).collect();
                buffer.get_mut(to..to.saturating_add(copied.len())).unwrap().copy_from_slice(&copied);
                place(to)
            }
            Call::CopyTexts { to, from, length } => {
                let copied: Vec<u8> = string(text, from).iter().copied().chain(core::iter::repeat(0)).take(length).collect();
                buffer.get_mut(to..to.saturating_add(length)).unwrap().copy_from_slice(&copied);
                place(to)
            }
            Call::FindLast { at, byte } => {
                let each: Vec<u8> = string(text, at).iter().copied().chain([0]).collect();
                each.iter().rposition(|found| *found == byte).map_or(0, |offset| place(at.saturating_add(offset)))
            }
            Call::Text { at, needle } => {
                let (hay, needle) = (string(text, at), string(text, needle));
                (0..=hay.len()).find(|offset| hay.get(*offset..).unwrap().starts_with(needle)).map_or(0, |offset| place(at.saturating_add(offset)))
            }
            Call::Span { at, accept } => {
                let accept = string(text, accept);
                u64::try_from(string(text, at).iter().take_while(|byte| accept.contains(byte)).count()).unwrap()
            }
            Call::FindByte { at, byte, length } => {
                let found = text.iter().skip(at).take(length).position(|each| *each == byte);
                found.map_or(0, |offset| place(at.saturating_add(offset)))
            }
            // (macOS の memmem は、空の針を見つけない)
            Call::FindBytes { at, length, needle, size } => {
                let hay = text.get(at..at.saturating_add(length)).unwrap();
                let needle = text.get(needle..needle.saturating_add(size)).unwrap();
                let found = if needle.is_empty() { None } else { hay.windows(needle.len()).position(|window| window == needle) };
                found.map_or(0, |offset| place(at.saturating_add(offset)))
            }
            Call::Pattern { to, from, length } => {
                let pattern = text.get(from..from.saturating_add(16)).unwrap();
                buffer.get_mut(to..to.saturating_add(length)).unwrap().iter_mut().zip(pattern.iter().cycle()).for_each(|(to, byte)| *to = *byte);
                0
            }
            Call::Checked { to, length, .. } => {
                buffer.copy_within(32..32_usize.saturating_add(length), to);
                place(to)
            }
        };
        (value, buffer)
    }

    fn call() -> impl Strategy<Value = Call> {
        let byte = prop::sample::select(vec![0_u8, 1, b'a', 0x80, 0xFF]);
        const HALF: usize = SIZE / 2;
        prop_oneof![
            (0..HALF, HALF..SIZE, 0..=16_usize).prop_map(|(to, from, length)| Call::Copy { to: to.min(HALF.saturating_sub(length)), from: from.min(SIZE.saturating_sub(length)), length }),
            (0..40_usize, 0..40_usize, 0..=24_usize).prop_map(|(to, from, length)| Call::Move { to, from, length }),
            (0..40_usize, any::<u8>(), 0..=24_usize).prop_map(|(to, byte, length)| Call::Set { to, byte, length }),
            (0..40_usize, 0..=24_usize).prop_map(|(to, length)| Call::Zero { to, length }),
            (0..40_usize, 0..40_usize, 0..=24_usize).prop_map(|(a, b, length)| Call::Compare { a, b, length }),
            (0..SIZE).prop_map(|at| Call::Length { at }),
            (0..SIZE, 0..SIZE).prop_map(|(a, b)| Call::CompareText { a, b }),
            (0..SIZE, 0..SIZE, 0..=24_usize).prop_map(|(a, b, length)| Call::CompareTexts { a, b, length }),
            (0..SIZE, byte.clone()).prop_map(|(at, byte)| Call::Find { at, byte }),
            (0..SIZE, byte.clone()).prop_map(|(at, byte)| Call::FindLast { at, byte }),
            // (写し元は後ろの半分、行き先は前の半分。文字列は必ず 0 で終わる)
            (0..HALF, HALF..SIZE).prop_map(|(to, from)| Call::CopyText { to: to.min(HALF.saturating_sub(SIZE.saturating_sub(from))), from }),
            (0..HALF, HALF..SIZE, 0..=HALF).prop_map(|(to, from, length)| Call::CopyTexts { to: to.min(HALF.saturating_sub(length)), from, length }),
            (0..SIZE, 0..SIZE).prop_map(|(at, needle)| Call::Text { at, needle }),
            (0..SIZE, 0..SIZE).prop_map(|(at, accept)| Call::Span { at, accept }),
            (0..40_usize, byte, 0..=24_usize).prop_map(|(at, byte, length)| Call::FindByte { at, byte, length }),
            (0..40_usize, 0..=24_usize, 0..40_usize, 0..=4_usize).prop_map(|(at, length, needle, size)| Call::FindBytes { at, length, needle, size }),
            (0..HALF, HALF..48_usize, 0..=HALF).prop_map(|(to, from, length)| Call::Pattern { to: to.min(HALF.saturating_sub(length)), from, length }),
            (any::<bool>(), 0..16_usize, 0..=16_usize, 0..=16_usize).prop_map(|(move_it, to, length, more)| Call::Checked { move_it, to, length, room: length.saturating_add(more) }),
        ]
    }

    /// 同じバイトが長く続く (比べる二つが長さの上限まで等しくなる) 中身。終わりは必ず 0。
    fn text() -> impl Strategy<Value = [u8; SIZE]> {
        prop::collection::vec(prop_oneof![12 => Just(b'a'), 1 => prop::sample::select(vec![0_u8, 1, b'b', 0x80, 0xFF])], SIZE - 1).prop_map(|bytes| {
            let mut text = [0; SIZE];
            text.iter_mut().zip(bytes).for_each(|(to, byte)| *to = byte);
            text
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        #[test]
        fn each_function_does_what_its_model_does(call in call(), text in text()) {
            let (value, buffer) = model(call, &text);
            let mut expected = value.to_le_bytes().to_vec();
            expected.extend_from_slice(&[0; 8]);
            expected.extend_from_slice(&buffer);
            prop_assert_eq!(execute(call, &text), (End::Exited(0), hex(&expected)));
        }
    }

    /// 行き先より長く書こうとすれば、書く前に abort する。
    #[test]
    fn a_write_past_the_room_aborts() {
        for move_it in [false, true] {
            let (end, out) = execute(Call::Checked { move_it, to: 0, length: 5, room: 4 }, &[1; SIZE]);
            assert_eq!((end, out), (End::Signaled(Signal::Abort), String::new()));
        }
    }
}
