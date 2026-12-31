use proptest::prelude::*;

use super::termios::{self, Local};
use super::{Discipline, Signaled, Termios, TERMIOS_SIZE};

/// 初めの設定から旗を足し引きした設定。
fn settings(input: (u32, u32), output: (u32, u32), local: (u32, u32)) -> Termios {
    let mut bytes = Termios::default().bytes();
    for (at, (set, clear)) in [(0, input), (4, output), (12, local)] {
        for (index, byte) in bytes.iter_mut().skip(at).take(4).enumerate() {
            let part = |value: u32| value.to_le_bytes().get(index).copied().unwrap_or(0);
            *byte = (*byte | part(set)) & !part(clear);
        }
    }
    Termios::read(&bytes)
}

/// `typed` を打って、従属側が読むものと、元側に出るもの。実機 (Linux 6.18) の疑似端末で測った形。
fn typed(termios: &Termios, typed: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<Signaled>) {
    let mut discipline = Discipline::default();
    let mut signals = Vec::new();
    for &byte in typed {
        signals.extend(discipline.receive(termios, byte));
    }
    let mut read = Vec::new();
    while let Some(bytes) = discipline.read(termios, 4096) {
        read.extend(bytes);
    }
    let shown = discipline.take_output(1 << 20).unwrap_or_default();
    (read, shown, signals)
}

fn default_case(input: &[u8], read: &[u8], shown: &[u8]) {
    let (got_read, got_shown, _) = typed(&Termios::default(), input);
    assert_eq!((got_read.as_slice(), got_shown.as_slice()), (read, shown), "{input:?}");
}

#[test]
fn input_is_handled_like_linux() {
    default_case(b"abc\n", b"abc\n", b"abc\r\n");
    default_case(b"ab\x7fc\r", b"ac\n", b"ab\x08 \x08c\r\n");
    default_case(b"abc def\x17\n", b"abc \n", b"abc def\x08 \x08\x08 \x08\x08 \x08\r\n");
    default_case(b"abc\x15xy\n", b"xy\n", b"abc\x08 \x08\x08 \x08\x08 \x08xy\r\n");
    default_case(b"a\x04", b"a", b"a");
    default_case(b"a\x16\x03b\n", b"a\x03b\n", b"a^\x08^Cb\r\n");
    default_case(b"x\x12\n", b"x\n", b"x^R\r\nx\r\n");
    default_case(b"a\tb\x7f\x7f\n", b"a\n", b"a\tb\x08 \x08\x08\x08\x08\x08\x08\x08\x08\r\n");
    default_case(b"a\x01\x7f\n", b"a\n", b"a^A\x08 \x08\x08 \x08\r\n");
    default_case(b"\x7f\n", b"\n", b"\r\n");
    default_case(b"ab\t\tc\x7f\x7f\x7f\x7f\n", b"a\n", &[&b"ab\t\tc\x08 \x08"[..], &[8; 14], b"\x08 \x08\r\n"].concat());
    default_case(b"abc def  \x17x\n", b"abc x\n", b"abc def  \x08 \x08\x08 \x08\x08 \x08\x08 \x08\x08 \x08x\r\n");
    default_case(b"a-b_c \x17\n", b"a-\n", b"a-b_c \x08 \x08\x08 \x08\x08 \x08\x08 \x08\r\n");
    default_case(b"ab\x1acd\x1c\n", b"\n", b"^\\\r\n");
    default_case(b"ab\x16\x7f\x16\n\n", b"ab\x7f\n\n", b"ab^\x08^?^\x08^J\r\n");
    default_case(b"\x16\x04\n", b"\x04\n", b"^\x08^D\r\n");
    let cases: [(Termios, &[u8], &[u8], &[u8]); 9] = [
        (settings((0, 0), (0, 0), (0, 0o4000)), b"abc\x15x\n", b"x\n", b"abc^U\r\nx\r\n"),
        (settings((0, 0), (0, 0), (0, 0o4040)), b"abc\x15x\n", b"x\n", b"abc^Ux\r\n"),
        (settings((0, 0), (0, 0), (0, 0o20)), b"abc\x7f\x7fx\n", b"ax\n", b"abc^?^?x\r\n"),
        (settings((0, 0), (0, 0), (0o2000, 0)), b"abc\x7f\x7fx\x7f\x7f\x7f\n", b"\n", b"abc\\cb/x\\xa/\r\n"),
        (settings((0, 0), (0, 0), (0o100, 0o10)), b"ab\n", b"ab\n", b"\r\n"),
        (settings((termios::INLCR, 0), (0, 0), (0, 0)), b"a\r\n", b"a\n", b"a\r\n^M"),
        (settings((0, termios::ICRNL), (0, 0), (0, 0)), b"a\r\n", b"a\r\n", b"a^M\r\n"),
        (settings((termios::IUTF8, 0), (0, 0), (0, 0)), b"\xc3\xa9\x7f\n", b"\n", b"\xc3\xa9\x08 \x08\r\n"),
        (settings((termios::ISTRIP, 0), (0, 0), (0, 0)), b"\xe1b\n", b"ab\n", b"ab\r\n"),
    ];
    for (termios, input, read, shown) in cases {
        let (got_read, got_shown, _) = typed(&termios, input);
        assert_eq!((got_read.as_slice(), got_shown.as_slice()), (read, shown), "{input:?}");
    }
    let (read, shown, signals) = typed(&Termios::default(), b"ab\x03cd\n");
    assert_eq!((read.as_slice(), shown.as_slice(), signals), (&b"cd\n"[..], &b"^Ccd\r\n"[..], vec![Signaled::Interrupt]));
    let (read, shown, _) = typed(&settings((0, 0), (0, 0), (Local::NO_FLUSH, 0)), b"ab\x03cd\n");
    assert_eq!((read.as_slice(), shown.as_slice()), (&b"abcd\n"[..], &b"ab^Ccd\r\n"[..]));
}

#[test]
fn written_output_is_processed() {
    let cases: [((u32, u32), &[u8], &[u8]); 6] = [
        ((0, 0), b"out\nx\ry\t\n", b"out\r\nx\ry\t\r\n"),
        ((termios::OCRNL, 0), b"a\rb\n\tc\n", b"a\nb\r\n\tc\r\n"),
        ((termios::ONOCR, 0), b"\rab\r\r", b"ab\r"),
        ((termios::ONLRET, termios::ONLCR), b"ab\nc", b"ab\nc"),
        ((termios::XTABS, 0), b"ab\tc\n", b"ab      c\r\n"),
        ((termios::OLCUC, 0), b"abC\n", b"ABC\r\n"),
    ];
    for (output, written, shown) in cases {
        let termios = settings((0, 0), output, (0, 0));
        let mut discipline = Discipline::default();
        assert_eq!(discipline.write(&termios, written), written.len());
        assert_eq!(discipline.take_output(100).unwrap_or_default(), shown, "{written:?}");
    }
    // 消すタブの桁は、入力の前に出した字 (促し) も数える。
    let termios = Termios::default();
    let mut discipline = Discipline::default();
    discipline.write(&termios, b"$ ");
    for &byte in b"a\t\x7f\n" {
        discipline.receive(&termios, byte);
    }
    assert_eq!(discipline.take_output(100).unwrap_or_default(), b"$ a\t\x08\x08\x08\x08\x08\r\n");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_carrier_flag_changes_nothing_else(bytes: [u8; 36], ignored: bool) {
        let settings = Termios::read(&bytes);
        let changed = settings.ignoring_carrier(ignored);
        prop_assert_eq!(changed.carrier_ignored(), ignored);
        prop_assert_eq!(changed.ignoring_carrier(settings.carrier_ignored()), settings);
    }

    #[test]
    fn lines_are_read_one_at_a_time(lines in prop::collection::vec("[a-z]{0,8}", 1..6), room in 1_usize..10) {
        let termios = Termios::default();
        let mut discipline = Discipline::default();
        for line in &lines {
            for &byte in line.as_bytes().iter().chain(b"\n") {
                discipline.receive(&termios, byte);
            }
        }
        for line in &lines {
            let mut got = Vec::new();
            while !got.ends_with(b"\n") {
                let part = discipline.read(&termios, room).unwrap();
                prop_assert!(part.len() <= room);
                got.extend(part);
            }
            prop_assert_eq!(got, format!("{line}\n").into_bytes());
        }
        prop_assert_eq!(discipline.read(&termios, room), None);
    }

    #[test]
    fn stopped_output_waits(before in "[a-z]{1,8}", held in "[a-z]{1,8}") {
        let termios = Termios::default();
        let mut discipline = Discipline::default();
        for &byte in before.as_bytes().iter().chain(b"\x13") {
            discipline.receive(&termios, byte);
        }
        prop_assert_eq!(discipline.write(&termios, held.as_bytes()), 0);
        // 止める前の出力は読める。止めている間のこだまは、再開するまで出ない。
        prop_assert_eq!(discipline.take_output(100), Some(before.clone().into_bytes()));
        discipline.receive(&termios, b'x');
        prop_assert_eq!(discipline.take_output(100), None);
        discipline.receive(&termios, 17);
        prop_assert_eq!(discipline.take_output(100), Some(b"x".to_vec()));
    }

    #[test]
    fn leaving_line_mode_releases_the_line(partial in "[a-z]{1,8}") {
        let line = Termios::default();
        let raw = settings((0, 0), (0, 0), (0, Local::CANONICAL));
        let mut discipline = Discipline::default();
        for &byte in partial.as_bytes() {
            discipline.receive(&line, byte);
        }
        prop_assert_eq!(discipline.read(&line, 10), None);
        discipline.reconfigure(&line, &raw);
        prop_assert_eq!(discipline.read(&raw, 10), Some(partial.into_bytes()));
    }

    #[test]
    fn the_structure_reads_back(bytes: [u8; TERMIOS_SIZE]) {
        prop_assert_eq!(Termios::read(&bytes).bytes(), bytes);
    }
}
