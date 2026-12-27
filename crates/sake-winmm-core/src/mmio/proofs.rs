//! mmio のファイルの状態の Kani の証明。

use super::any::{any_file, placed_file, same};
use super::{File, Held, INFO_WORDS, span};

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
    file.place(Held { buffer: start.buffer, size: start.size });
    assert!(file.end_write == start.end_write && file.next == start.buffer && file.end_read == start.buffer);
}

/// 番地の間の数は前後が逆なら 0。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_mmio_distances() {
    let (from, to): (u32, u32) = (kani::any(), kani::any());
    assert_eq!(i64::from(span(from, to)), (i64::from(to) - i64::from(from)).max(0));
}

/// 読み書きと満たすことは、位置と読める終わりを数だけ動かし、書き出す数は読める終わりと先頭の差。
#[kani::proof]
#[kani::unwind(2)]
fn winmm_mmio_fill_spans() {
    let mut file = super::any::any_file();
    let got: u32 = kani::any();
    let disk = file.disk_at;
    file.transferred(got);
    assert_eq!(file.disk_at, disk.wrapping_add(got));
    file.filled(got);
    assert!(file.end_read == file.buffer.wrapping_add(got) && file.pending() == got);
}
