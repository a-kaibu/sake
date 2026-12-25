//! 性質試験: msvcrt の整数の読み書き (`guest/crtprop.c`) を、任意の文字列と数で Rust の計算と比べる。同じゲストの固定の行は
//! Windows 実機 (`guest/crtprop.golden`) と同じことを、ゲストの一覧の試験が確かめる。

#[cfg(test)]
mod msvcrtprop {
    use proptest::prelude::*;
    use sake_windows::Run;

    const ERANGE: u32 = 34;

    /// 読ませる一行: 基数と、空白・符号・接頭辞・数字・続く字。
    #[derive(Clone, Debug)]
    struct Parsed {
        radix: u32,
        line: String,
        negative: bool,
        magnitude: u128,
        end: usize,
    }

    fn parsed() -> impl Strategy<Value = Parsed> {
        let base = prop_oneof![(2u32..=36).prop_map(|radix| (radix, radix, "")), Just((0, 8, "0")), Just((0, 10, "")), Just((0, 16, "0x")), Just((16, 16, "0X"))];
        let digits = proptest::collection::vec((0u32..36, any::<bool>()), 0..24);
        let sign = prop_oneof![Just(""), Just("+"), Just("-")];
        (base, "[ \t]{0,3}", sign, digits, "([,.;!_][0-9a-z ]{0,3})?").prop_map(|((radix, base, prefix), space, sign, digits, rest)| {
            let mut number: String = digits.iter().filter_map(|&(digit, upper)| std::char::from_digit(digit.checked_rem(base).unwrap_or_default(), base).map(|c| if upper { c.to_ascii_uppercase() } else { c })).collect();
            // 基数 0 で 10 進を読ませる数は、8 進にならないように 0 で始めない。
            if radix == 0 && base == 10 {
                number = number.trim_start_matches('0').to_owned();
            }
            let prefix = if number.is_empty() { "" } else { prefix };
            let magnitude = number.chars().filter_map(|c| c.to_digit(base)).fold(0u128, |sum, digit| sum.saturating_mul(u128::from(base)).saturating_add(u128::from(digit)));
            let head = format!("{space}{sign}{prefix}{number}");
            let end = if number.is_empty() { 0 } else { head.len() };
            Parsed { radix, negative: sign == "-", magnitude, end, line: format!("{head}{rest}") }
        })
    }

    /// 符号つきで `low..=high` に収める読み (strtol・_strtoi64)。
    fn signed(case: &Parsed, low: i128, high: i128) -> (i128, u32) {
        let size = i128::try_from(case.magnitude).unwrap_or(i128::MAX);
        let value = if case.negative { size.saturating_neg() } else { size };
        if value < low {
            (low, ERANGE)
        } else if value > high {
            (high, ERANGE)
        } else {
            (value, 0)
        }
    }

    /// strtoul: 大きさが収まらなければ最大の値で、どちらでも `-` は 2 の補数にする。
    fn unsigned(case: &Parsed) -> (u32, u32) {
        let (size, errno) = u32::try_from(case.magnitude).map_or((u32::MAX, ERANGE), |size| (size, 0));
        (if case.negative { size.wrapping_neg() } else { size }, errno)
    }

    fn parsed_answer(case: &Parsed) -> String {
        let (long, long_errno) = signed(case, i32::MIN.into(), i32::MAX.into());
        let (wide, wide_errno) = signed(case, i64::MIN.into(), i64::MAX.into());
        let (ulong, ulong_errno) = unsigned(case);
        let end = case.end;
        // 2 の補数の下の 32 ビットと 64 ビット。
        let long = long & i128::from(u32::MAX);
        let wide = wide & i128::from(u64::MAX);
        format!("s {long:016x}@{end:x}e{long_errno:x} {ulong:016x}@{end:x}e{ulong_errno:x} {wide:016x}@{end:x}e{wide_errno:x}")
    }

    fn in_radix(mut value: u64, radix: u32) -> String {
        let mut digits = Vec::new();
        loop {
            let digit = u32::try_from(value.checked_rem(u64::from(radix)).unwrap_or_default()).unwrap_or_default();
            digits.extend(std::char::from_digit(digit, radix));
            value = value.checked_div(u64::from(radix)).unwrap_or_default();
            if value == 0 {
                break;
            }
        }
        digits.iter().rev().collect()
    }

    /// _i64toa・_itoa・_ultoa の字。10 進の負の数だけ `-` を付け、他の基数は 2 の補数を書く。
    fn written_answer(value: u64, radix: u32) -> String {
        let low = u32::try_from(value & u64::from(u32::MAX)).unwrap_or_default();
        let wide = if radix == 10 { value.cast_signed().to_string() } else { in_radix(value, radix) };
        let int = if radix == 10 { low.cast_signed().to_string() } else { in_radix(low.into(), radix) };
        format!("w {wide} {int} {}", in_radix(low.into(), radix))
    }

    fn answers(input: &str) -> Result<Vec<String>, TestCaseError> {
        let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == "crtprop").ok_or_else(|| TestCaseError::fail("crtprop"))?;
        let mut host = sake_host_fake::FakeHost::new(sake_host_fake::Behavior::default());
        let program = sake::run::Program::exe(guest.exe).with_stdin(sake::run::Stdin::Pipe(input.as_bytes()));
        host.run(program, sake::run::Options::default());
        Ok(String::from_utf8_lossy(host.stdout()).lines().map(str::to_owned).collect())
    }

    /// 値は、端の近くと任意の値を混ぜる。
    fn value() -> impl Strategy<Value = u64> {
        let edges = [0u64, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0x7FFF_FFFF_FFFF_FFFF, 0x8000_0000_0000_0000, u64::MAX];
        prop_oneof![any::<u64>(), (proptest::sample::select(edges.to_vec()), 0u64..3).prop_map(|(edge, step)| edge.wrapping_add(step).wrapping_sub(1))]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 13, ..ProptestConfig::default() })]

        #[test]
        fn integers_are_read_like_rust_reads_them(cases in proptest::collection::vec(parsed(), 40)) {
            let input: String = cases.iter().map(|case| ["s ", &format!("{:x}", case.radix), " ", &case.line, "\n"].concat()).collect();
            prop_assert_eq!(answers(&input)?, cases.iter().map(parsed_answer).collect::<Vec<_>>());
        }

        #[test]
        fn integers_are_written_like_rust_writes_them(cases in proptest::collection::vec((value(), 2u32..=36), 40)) {
            let input = cases.iter().map(|&(value, radix)| format!("w {radix:x} {:x} {:x}", value >> 32, value & 0xFFFF_FFFF)).collect::<Vec<_>>().join("\n");
            prop_assert_eq!(answers(&input)?, cases.iter().map(|&(value, radix)| written_answer(value, radix)).collect::<Vec<_>>());
        }
    }
}
