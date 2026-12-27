//! 名前の詰め方・手続きの頼みと、mmio の関数の進み方 (覚えた
//! 答えの使い方・欄の写し・入れ物の中の位置・写す範囲) の性質。進み方の答えは、手続きと kernel32 の返しうる全ての値。
//! Windows 実機との照合は guest/mmio*.c の縦断試験。

use super::procs::Request;
use sake_winmm_core::mmio::any::{any_file, placed_file, same};
use sake_winmm_core::mmio::{DIRTY, File, INFO_WORDS};
use super::machine::Machine;
use super::want::{Answer, DONE, Device, Disk, FAILED, First, Operation, Source, Stop, Want};
use super::fourcc;

/// mmioInstallIOProc は一つの頼みの旗だけを受け、MMIO_GLOBALPROC は据えるときだけ付けられる。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_requests() {
    let flags: u32 = kani::any();
    let expected = match flags {
        0 => Some(Request::Nothing),
        0x1_0000 | 0x1001_0000 => Some(Request::Install),
        0x2_0000 => Some(Request::Remove),
        0x4_0000 => Some(Request::Find),
        _ => None,
    };
    assert!(Request::of(flags) == expected);
}

/// 5 文字までの名前: 先頭の 4 文字を小さい端に並べ、足りない所は空白、大文字にするのは ASCII の小文字だけ。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_fourcc_padding() {
    let bytes: [u8; 5] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= bytes.len());
    let upper: bool = kani::any();
    let code = fourcc(&bytes[..len], upper).to_le_bytes();
    let at: usize = kani::any();
    kani::assume(at < 4);
    let expected = if at >= len {
        b' '
    } else if upper && bytes[at] >= b'a' && bytes[at] <= b'z' {
        bytes[at] - 32
    } else {
        bytes[at]
    };
    assert_eq!(code[at], expected);
}

/// 答えは頼んだ順に一度ずつ使い、尽きた所の頼みで止まる。手続きから返った状態だけが今の状態を替える。
#[kani::proof]
#[kani::unwind(21)]
fn winmm_mmio_replay() {
    let start = any_file();
    let value: u32 = kani::any();
    let after = if kani::any() { Some(any_file()) } else { None };
    let mut answer = Answer::one(value);
    assert!(answer.value() == value && answer.file.is_none());
    answer.file = after;
    let past = [answer];
    let mut machine = Machine::new(start, Device::Disk, &past);
    let (first, second) = (Want::Free { at: kani::any() }, Want::Load { at: kani::any() });
    assert!(machine.ask(first) == Ok(answer));
    assert!(same(&machine.file, &after.unwrap_or(start)));
    let kept = machine.file;
    assert!(machine.ask(second) == Err(Stop::Want(second)));
    assert!(machine.ask(first) == Err(Stop::Want(first)) && same(&machine.file, &kept));
}

/// 読み書きの成功は手続きの位置を数だけ進め、失敗は動かさない。
#[kani::proof]
#[kani::unwind(2)]
fn winmm_mmio_disk_moves() {
    let start = any_file();
    let answer = Answer { words: kani::any(), file: None };
    let mut machine = Machine::new(start, Device::Disk, &[]);
    let got = machine.moved(answer);
    if answer.words[0] == 0 {
        assert!(got == FAILED && same(&machine.file, &start));
    } else {
        assert_eq!(got, answer.words[1]);
        assert_eq!(machine.file.disk_at.wrapping_sub(start.disk_at), got);
        machine.file.disk_at = start.disk_at;
        assert!(same(&machine.file, &start));
    }
}

/// メモリのファイルは、渡した入れ物なら何も頼まずにその全てを読める中身にして開き、入れ物が無ければ大きさ (MMIO_ALLOCBUF で 0 なら 8192) だけ確保して印を付ける。
/// 大きさの負の入れ物は確保しない。
#[kani::proof]
#[kani::unwind(3)]
fn winmm_mmio_memory_info() {
    let start = any_file();
    let operation = Operation::Open { named: kani::any() };
    let place: u32 = kani::any();
    let past = [Answer::one(place)];
    let size = if start.flags & 0x1_0000 != 0 && start.size == 0 { 8192 } else { start.size };
    let asks = start.buffer == 0 && size != 0;
    let first = Machine::new(start, Device::Memory, &[]).run(operation);
    if asks && size > 0x7FFF_FFFF {
        assert!(matches!(first, Err(Stop::Refuse(_))));
        return;
    }
    assert!(first == if asks { Err(Stop::Want(Want::Allocate { size })) } else { Ok(DONE) });
    let mut machine = Machine::new(start, Device::Memory, &past);
    let got = machine.run(operation);
    if asks && place == 0 {
        assert!(matches!(got, Err(Stop::Refuse(_))));
        return;
    }
    let (file, buffer) = (machine.file, if asks { place } else { start.buffer });
    assert!(got == Ok(DONE) && (file.flags & 0x1_0000 != 0) == asks);
    assert!(file.buffer == buffer && file.size == size && file.next == buffer);
    assert!(file.end_read == buffer.wrapping_add(size) && file.end_write == file.end_read);
}

/// メモリのファイルの読みは、残りと求めた数の短い方だけを今の位置から一度に写し、その数だけ進む。負の数は何もしない。
#[kani::proof]
#[kani::unwind(2)]
fn winmm_mmio_readable() {
    let start = placed_file();
    let (to, count): (u32, u32) = (kani::any(), kani::any());
    let past = [Answer::one(0)];
    let first = Machine::new(start, Device::Memory, &[]).run(Operation::Read { to, count });
    let part = if count.cast_signed() < 0 { 0 } else { count.min(start.end_read.saturating_sub(start.next)) };
    if part == 0 {
        assert!(first == Ok(0));
        return;
    }
    assert!(first == Err(Stop::Want(Want::Copy { to, from: Source::Guest(start.next), count: part })));
    let mut machine = Machine::new(start, Device::Memory, &past);
    assert!(machine.run(Operation::Read { to, count }) == Ok(part));
    assert!(machine.file.next == start.next + part && machine.file.end_read == start.end_read);
}

/// メモリのファイルの書きは、収まれば全てを今の位置へ一度に写し、収まらなければ (伸ばさない指定なら) 何もせずに -1。
#[kani::proof]
#[kani::unwind(2)]
fn winmm_mmio_memory_write() {
    let mut start = placed_file();
    start.info[0] = 0;
    let (from, count): (u32, u32) = (kani::any(), kani::any());
    let past = [Answer::one(0)];
    let operation = Operation::Write { from, count };
    let mut machine = Machine::new(start, Device::Memory, &[]);
    let first = machine.run(operation);
    let room = start.end_write - start.next;
    if count.cast_signed() < 0 || count > room {
        assert!(first == Ok(FAILED) && same(&machine.file, &start));
    } else if count == 0 {
        assert!(first == Ok(0) && same(&machine.file, &start));
    } else {
        assert!(first == Err(Stop::Want(Want::Copy { to: start.next, from: Source::Guest(from), count })));
        let mut machine = Machine::new(start, Device::Memory, &past);
        assert!(machine.run(operation) == Ok(count));
        assert_eq!(machine.file.next, start.next + count);
        assert_eq!(machine.file.end_read, start.end_read.max(start.next + count));
        assert!(machine.file.flags & DIRTY != 0);
    }
}

/// kernel32 のファイルの、正しい答え (読み書きした数は頼んだ数まで) の列。
fn disk_answers<const N: usize>() -> [Answer; N] {
    kani::any::<[[u32; 5]; N]>().map(|words| Answer { words, file: None })
}

/// 書いたままの中身の無い、入れ物のある kernel32 のファイルの `operation` が、答え `past` の後で写すバイトは常に入れ物の中で、写す先と元は求めた範囲 (`at` から
/// `count` バイト) の中。答えの後も入れ物の欄は正しいので、何度答えても同じ。
fn copies_stay_inside(start: File, operation: Operation, past: &[Answer], (at, count): (u32, u32)) {
    let mut machine = Machine::new(start, Device::Disk, past);
    let got = machine.run(operation);
    let file = machine.file;
    assert!(file.buffer == start.buffer && file.end_write == start.end_write);
    assert!(file.buffer <= file.next && file.next <= file.end_write && file.end_read <= file.end_write);
    if let Err(Stop::Want(Want::Copy { to, from: Source::Guest(from), count: part })) = got {
        let (inner, outer) = if matches!(operation, Operation::Read { .. }) { (from, to) } else { (to, from) };
        assert!(inner >= file.buffer && part <= file.end_write - inner);
        assert!(outer >= at && u64::from(outer) + u64::from(part) <= u64::from(at) + u64::from(count));
    }
}

/// 書いたままの中身が無く、手続きの位置が入れ物の先頭と合った状態。
fn clean_file() -> File {
    let mut start = placed_file();
    start.flags &= !DIRTY;
    start.disk_at = start.buffer_at;
    start
}

/// 回らない番地の範囲で、長さは 31 ビット。
fn any_range() -> (u32, u32) {
    let (at, count): (u32, u32) = (kani::any(), kani::any());
    kani::assume(at.checked_add(count).is_some() && count <= 0x7FFF_FFFF);
    (at, count)
}

/// 読める中身の残る状態からの読みは、[`copies_stay_inside`]。
#[kani::proof]
#[kani::unwind(3)]
fn winmm_mmio_read_copies() {
    let (start, (at, count)) = (clean_file(), any_range());
    kani::assume(start.next < start.end_read);
    copies_stay_inside(start, Operation::Read { to: at, count }, &[], (at, count));
}

/// 読める中身の尽きた状態から、入れ物の大きさまでの任意の数で満たした後の読みは、[`copies_stay_inside`]。
#[kani::proof]
#[kani::unwind(3)]
fn winmm_mmio_read_filled() {
    let (mut start, (at, count)) = (clean_file(), any_range());
    start.end_read = start.next;
    start.disk_at = start.position();
    let past = disk_answers::<1>();
    kani::assume(past[0].words[1] <= start.size);
    copies_stay_inside(start, Operation::Read { to: at, count }, &past, (at, count));
}

/// 書きは、入れ物に写した後まで [`copies_stay_inside`]。
#[kani::proof]
#[kani::unwind(3)]
fn winmm_mmio_write_copies() {
    let (start, (from, count)) = (clean_file(), any_range());
    let past = [Answer::one(0)];
    copies_stay_inside(start, Operation::Write { from, count }, &past[..usize::from(kani::any::<bool>())], (from, count));
}

/// 書き出しは、入れ物の先頭から読める終わりまでを一度に書き、全て書けたときだけ書いたままの印を消す。
#[kani::proof]
#[kani::unwind(3)]
fn winmm_mmio_write_back() {
    let mut start = placed_file();
    start.disk_at = start.buffer_at;
    let operation = Operation::Flush { flags: 0 };
    let length = start.end_read.max(start.next) - start.buffer;
    let first = Machine::new(start, Device::Disk, &[]).run(operation);
    if start.flags & DIRTY == 0 {
        assert!(first == Ok(DONE));
        return;
    }
    let handle = start.info[0];
    assert!(first == Err(Stop::Want(Want::Disk(Disk::Write { handle, from: Source::Guest(start.buffer), count: length }))));
    let past = disk_answers::<1>();
    let mut machine = Machine::new(start, Device::Disk, &past);
    let got = machine.run(operation);
    let whole = past[0].words[0] != 0 && past[0].words[1] == length;
    assert_eq!(got == Ok(DONE), whole);
    assert_eq!(machine.file.flags & DIRTY == 0, whole);
    assert!(machine.file.next == start.next && machine.file.buffer_at == start.buffer_at);
}
