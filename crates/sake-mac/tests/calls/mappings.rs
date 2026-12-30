//! 対応づけ: 資源の不足、守られた対応づけ、確かめていない使い方、ファイルとの共有。

use kome::{Access, Limits, Resource};
use sake_host_fake::{Behavior, FakeHost};
use sake_mac::calls::{Libc, Pending, StandardPipe};
use sake_mac::end::{Case, End, Unsupported};
use sake_process::abort::Abort;

use crate::common::files;
use crate::guest::{DATA, Empty, Guest, OUT, Parts, REGION, SIZE};

/// 内容を置く資源が尽きれば、errno にはせずに止まる。
#[test]
fn memory_out_of_resources_stops() {
    let stopped = End::Aborted(Abort::Limit(Resource::Mappings));
    for limit in 1..6 {
        let mut guest = Guest { memory: Empty::new(Limits::DEFAULT.with_mappings(limit)), files: files(), host: FakeHost::new(Behavior::default()), input: Parts::new(&[b"abcdef"]), pipe: StandardPipe::default(), libc: Libc::default(), pending: Pending::default() };
        let fixed = |at: u64, size: u64, fd: u64, flags: u64| [at, size, 3, flags, fd, 0];
        assert_eq!(guest.call(197, &fixed(DATA, 1 << 20, u64::MAX, 0x1012)), Ok(Ok((DATA, 0))));
        guest.put(DATA, b"f\0");
        assert_eq!(guest.call(5, &[DATA, 0x202, 0o600]), Ok(Ok((3, 0))));
        // 離れた所に触れるか、途中を外すか、ファイルを置くたびに、対応が一つずつ増える
        let mut ends = Vec::new();
        ends.push(guest.memory.view().copy_out(&mut guest.files, DATA + 0x8_0000, b"x").map_err(End::from).map(|_| ()));
        ends.push(guest.memory.view().copy_in(&mut guest.files, DATA + 0xC_0000, &mut [0]).map_err(End::from).map(|_| ()));
        ends.push(guest.memory.view().touch(&mut guest.files, DATA + 0x4_0000, Access::Read).map(|signal| assert_eq!(signal, None)));
        ends.push(guest.call(73, &[DATA + 0x1000, 0x1000]).map(|answer| assert_eq!(answer, Ok((0, 0)))));
        ends.push(guest.call(197, &fixed(REGION, 0x1000, 3, 0x12)).map(|answer| assert_eq!(answer, Ok((REGION, 0)))));
        // (ファイルはまだ空で、書いたときに内容を置く)
        ends.push(guest.call(4, &[3, DATA, 1]).map(|answer| assert_eq!(answer, Ok((1, 0)))));
        let done = ends.iter().take_while(|end| end.is_ok()).count();
        assert!(ends.iter().all(|end| end.is_ok() || *end == Err(stopped)), "{ends:?}");
        assert_eq!(done, [0, 1, 2, 3, 5][usize::try_from(limit).unwrap() - 1], "{ends:?}");
        // 外せなければ、内容はそのまま
        assert_eq!(guest.get(DATA, 2), b"f\0");
    }
}

/// `MAP_TPRO` の対応づけは、書く権限を求めても読めるだけ。
#[test]
fn a_protected_mapping_only_reads() {
    let mut guest = Guest::new();
    assert_eq!(guest.call(197, &[REGION, 0x1000, 3, 0x8_1012, u64::MAX, 0]), Ok(Ok((REGION, 0))));
    assert_eq!(guest.memory.view().copy_out(&mut guest.files, REGION, b"x"), Ok(0));
    assert_eq!(guest.get(REGION, 1), [0]);
}

/// 本物で確かめていない使い方は、答えを作らずに止まる。
#[test]
fn unmeasured_mappings_stop() {
    let mut guest = Guest::new();
    guest.put(DATA, b"f\0");
    assert_eq!(guest.call(5, &[DATA, 0x202, 0o600]), Ok(Ok((3, 0))));
    let anonymous = |at: u64, flags: u64| [at, 0x1000, 3, flags, u64::MAX, 0];
    for (number, arguments, case) in [
        (197, anonymous(0x1000, 0x1002), Case::LowAddress),
        (197, anonymous(0, 0x1012), Case::LowAddress),
        (197, anonymous(0, 0x9002), Case::LowAddress),
        (73, [0, 0x1000, 0, 0, 0, 0], Case::PageZero),
        (74, [0, 0x1000, 1, 0, 0, 0], Case::PageZero),
        (65, [0, 0x1000, 0, 0, 0, 0], Case::PageZero),
        (74, [DATA, 0x1000, 0x20, 0, 0, 0], Case::Signing),
    ] {
        assert_eq!(guest.call(number, &arguments), Err(End::Unsupported(Unsupported::Use(number, case))), "{arguments:x?}");
    }
    assert_eq!(guest.call(0, &[197, 0, 0x1000, 3, 0x1002, u64::MAX]), Err(End::Unsupported(Unsupported::Use(197, Case::SixthArgument))));
    // 番地を選ばなければ、page zero のすぐ上の空き
    assert_eq!(guest.call(197, &anonymous(0, 0x1002)), Ok(Ok((DATA + SIZE, 0))));
}

/// 共有する対応づけとファイルは、どちらから書いても同じ内容。記述子と名前が無くなっても対応づけは残り、終わるときに
/// 書いたものはファイルにある。
#[test]
fn shared_mappings_follow_the_file() {
    const AT: u64 = DATA + 0x2_0000;
    let mut guest = Guest::with_hello(b'f', 0o600);
    assert_eq!(guest.call(197, &[AT, 0x1000, 3, 0x11, 3, 0]), Ok(Ok((AT, 0))));
    assert_eq!(guest.get(AT, 6), b"hello\0");
    // 対応づけへ書いたものは、次の読み出しが見る
    guest.put(AT, b"HE");
    assert_eq!(guest.call(153, &[3, OUT, 5, 0]), Ok(Ok((5, 0))));
    assert_eq!(guest.get(OUT, 5), b"HEllo");
    // ファイルへ書いたものは、対応づけが見る
    assert_eq!(guest.call(154, &[3, DATA + 0x100, 5, 5]), Ok(Ok((5, 0))));
    assert_eq!(guest.get(AT, 10), b"HEllohello");
    assert_eq!(guest.call(6, &[3]), Ok(Ok((0, 0))));
    assert_eq!(guest.call(10, &[DATA]), Ok(Ok((0, 0))));
    guest.put(AT + 1, b"i");
    assert_eq!(guest.get(AT, 3), b"Hil");
    // 名前の無いファイルも、対応づけが終わるまで内容がある
    assert_eq!(guest.memory.view().leave(&mut guest.files), Ok(()));
    assert_eq!(guest.files.audit(), Ok(()));
    assert_eq!(guest.memory.view().copy_in(&mut guest.files, AT, &mut [0]), Ok(0));
}
