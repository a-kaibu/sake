//! RIFF の純粋な規則 (塊の欄・探し方・塊の後の位置・親の終わり・名前の詰め方・番号・手続きの頼み) と、mmio の関数の進み方 (覚えた
//! 答えの使い方・欄の写し・入れ物の中の位置・写す範囲) の性質。進み方の答えは、手続きと kernel32 の返しうる全ての値。
//! Windows 実機との照合は guest/mmio*.c の縦断試験。

use super::chunk::{Chunk, Find, beyond_parent, chunk_end};
use super::procs::Request;
use super::file::{DIRTY, File, INFO_WORDS, span};
use super::machine::Machine;
use super::riff::written_size;
use super::want::{Answer, DONE, Device, Disk, FAILED, First, Opening, Operation, Source, Stop, Want, advanced, source_from};
use super::{fourcc, issue, issued};

/// 任意の塊。
fn any_chunk() -> Chunk {
    Chunk::from_words(kani::any())
}

/// 塊の欄は 5 語の MMCKINFO の順。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_chunk_words() {
    let words: [u32; 5] = kani::any();
    let chunk = Chunk::from_words(words);
    assert_eq!((chunk.id, chunk.size, chunk.form), (words[0], words[1], words[2]));
    assert_eq!((chunk.offset, chunk.flags), (words[3], words[4]));
}

/// 旗は測った四つだけを受け、名前は ckid、種類は RIFF・LIST と fccType を共に比べる。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_find_accepts() {
    let (flags, wanted): (u32, Chunk) = (kani::any(), any_chunk());
    let (id, form): (u32, u32) = (kani::any(), kani::any());
    match Find::of(flags, wanted) {
        None => assert!(!matches!(flags, 0 | 0x10 | 0x20 | 0x40)),
        Some(find) => {
            let expected = match flags {
                0 => true,
                0x10 => id == wanted.id,
                0x20 => id == 0x4646_4952 && form == wanted.form,
                0x40 => id == 0x5453_494C && form == wanted.form,
                _ => panic!("測っていない旗を受けた"),
            };
            assert_eq!(find.accepts(id, form), expected);
        }
    }
}

/// 塊の後の位置は、偶数に切り上げた大きさ (0xFFFFFFFF は 0) を足した 31 ビットの位置で、越えれば拒む。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_chunk_end() {
    let (offset, size): (u32, u32) = (kani::any(), kani::any());
    let rounded = if size == u32::MAX { 0 } else { u64::from(size) + u64::from(size % 2) };
    let end = u64::from(offset) + rounded;
    match chunk_end(offset, size) {
        Some(got) => assert_eq!(u64::from(got), end),
        None => assert!(end > 0x7FFF_FFFF),
    }
    assert!(end > 0x7FFF_FFFF || chunk_end(offset, size).is_some());
}

/// 中身が親の中身の終わり + 塊の頭 (8) 以後に始まる塊だけが親の外。
#[kani::proof]
#[kani::unwind(6)]
fn winmm_beyond_parent() {
    let (offset, parent): (u32, Chunk) = (kani::any(), any_chunk());
    let end = u64::from(parent.offset) + u64::from(parent.size) + 8;
    assert_eq!(beyond_parent(offset, parent), u64::from(offset) >= end);
}

/// 渡す HMMIO は NULL にならず、前に渡したどれとも違う (次の番号は必ず増える)。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_handles() {
    let next: u32 = kani::any();
    match issue(next) {
        Some((handle, after)) => {
            assert!(handle != 0 && after > handle);
            assert!(next == 0 || handle == next);
            assert!(issue(after).is_none_or(|(second, _)| second > handle));
            assert!(!issued(handle, next) && !issued(0, after));
            // 番号は初めの番号から 2 ずつ増えるので、次の番号も奇数。
            assert!(next % 2 == 0 && next != 0 || issued(handle, after) || handle < 0xF001);
        }
        None => assert!(next >= 0xFFFF_FFFE),
    }
}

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

/// 任意の状態。
fn any_file() -> File {
    File::from_words(kani::any())
}

/// 入れ物の欄が正しい状態: 入れ物は番地の終わりを越えず、今の位置と読める終わりは入れ物の中、書ける終わりは入れ物の終わり。
fn placed_file() -> File {
    let mut file = any_file();
    let end = file.buffer.checked_add(file.size);
    kani::assume(file.buffer != 0 && file.size <= 0x7FFF_FFFF && end == Some(file.end_write));
    kani::assume(file.buffer <= file.next && file.next <= file.end_write);
    kani::assume(file.buffer <= file.end_read && file.end_read <= file.end_write);
    file.buffer_at &= 0x3FFF_FFFF;
    file
}

/// 二つの状態の全ての欄が同じか (欄を一つずつ比べ、配列の比べ方の繰り返しを証明に持ち込まない)。
fn same(left: &File, right: &File) -> bool {
    let File { flags, code, procedure, task, size, buffer, next, end_read, end_write, buffer_at, disk_at, info: [first, second, third] } = *left;
    let held = right.flags == flags && right.code == code && right.procedure == procedure && right.task == task && right.size == size && right.buffer == buffer;
    let placed = right.next == next && right.end_read == end_read && right.end_write == end_write && right.buffer_at == buffer_at && right.disk_at == disk_at;
    held && placed && right.info[0] == first && right.info[1] == second && right.info[2] == third
}

/// 状態は MMIOINFO の欄の順の語と互いに写り、wErrorRet と予約は 0、最後は番号。
#[kani::proof]
#[kani::unwind(2)]
fn winmm_mmio_info_words() {
    let words: [u32; INFO_WORDS] = kani::any();
    let handle: u32 = kani::any();
    let file = File::from_words(words);
    let back = file.words(handle);
    assert!(same(&File::from_words(back), &file));
    let at: usize = kani::any();
    kani::assume(at < INFO_WORDS);
    let expected = match at {
        3 | 15 | 16 => 0,
        17 => handle,
        _ => words[at],
    };
    assert_eq!(back[at], expected);
}

/// 呼び手の MMIOINFO から取り込むのは dwFlags・pchNext・pchEndRead・pchEndWrite だけ。
#[kani::proof]
#[kani::unwind(2)]
fn winmm_mmio_given_fields() {
    let (before, given) = (any_file(), any_file());
    let mut file = before;
    file.take(&given);
    let (was, from, now) = (before.words(0), given.words(0), file.words(0));
    let at: usize = kani::any();
    kani::assume(at < INFO_WORDS);
    let expected = if matches!(at, 0 | 7 | 8 | 9) { from[at] } else { was[at] };
    assert_eq!(now[at], expected);
}

/// 旗の下の 2 ビットが読み書きを、0x70 の欄が共有を決め、作る旗だけが空のファイルを作る。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_opening() {
    let flags: u32 = kani::any();
    let opening = Opening::of(flags);
    assert_eq!(opening.access & 0x8000_0000 != 0, flags & 3 != 1);
    assert_eq!(opening.access & 0x4000_0000 != 0, flags & 3 != 0);
    assert_eq!(opening.access & 0x3FFF_FFFF, 0);
    let mode = flags >> 4 & 7;
    assert_eq!(opening.share & 1 != 0, mode != 1 && mode != 3);
    assert_eq!(opening.share & 2 != 0, mode != 1 && mode != 2);
    assert!(opening.share <= 3 && opening.create == (flags & 0x1000 != 0));
}

/// 番地の間の数は前後が逆なら 0、作った塊の大きさは中身の始まりからの数で前なら無く、書く元は番地だけが進む。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_spans() {
    let (from, to): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(i64::from(span(from, to)), (i64::from(to) - i64::from(from)).max(0));
    let (position, offset) = (from.cast_signed(), to.cast_signed());
    match written_size(from, to) {
        Some(size) => assert_eq!(i64::from(size), i64::from(position) - i64::from(offset)),
        None => assert!(position < offset),
    }
    let sum = from.wrapping_add(to);
    assert!(advanced(Source::Guest(from), to) == Source::Guest(sum) && source_from(Source::Guest(from), to) == First::Value(sum));
    assert!(advanced(Source::Zero, to) == Source::Zero && source_from(Source::Zero, to) == First::Zero);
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

/// 入れ物の中で動けるのは、符号つきの目当てが読める中身の間 (終わりを含む) のときだけで、動けば位置が目当てになり、動けなければ何も変わらない。空にしても位置は変わらない。
#[kani::proof]
#[kani::unwind(2)]
fn winmm_mmio_seek_inside() {
    let start = placed_file();
    let target: u32 = kani::any();
    let mut file = start;
    let first = i64::from(start.buffer_at);
    let last = first + i64::from(start.end_read - start.buffer);
    let wanted = i64::from(target.cast_signed());
    if file.move_inside(target) {
        assert!(first <= wanted && wanted <= last);
        assert_eq!(file.position(), target);
        assert!(file.buffer <= file.next && file.next <= file.end_read);
    } else {
        assert!(wanted < first || wanted > last);
        assert!(same(&file, &start));
    }
    let position = file.position();
    file.empty();
    assert!(file.position() == position && file.next == file.buffer && file.end_read == file.buffer);
    file.place(start.buffer, start.size);
    assert!(file.end_write == start.end_write && file.next == start.buffer && file.end_read == start.buffer);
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
