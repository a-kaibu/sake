//! mmio のファイルの状態の Kani の証明で使う任意の値と比べ方。winmm の証明も使う。

use super::File;

/// 任意の状態。
#[must_use]
pub fn any_file() -> File {
    File::from_words(kani::any())
}

/// 入れ物の欄が正しい状態: 入れ物は番地の終わりを越えず、今の位置と読める終わりは入れ物の中、書ける終わりは入れ物の終わり。
#[must_use]
pub fn placed_file() -> File {
    let mut file = any_file();
    let end = file.buffer.checked_add(file.size);
    kani::assume(file.buffer != 0 && file.size <= 0x7FFF_FFFF && end == Some(file.end_write));
    kani::assume(file.buffer <= file.next && file.next <= file.end_write);
    kani::assume(file.buffer <= file.end_read && file.end_read <= file.end_write);
    file.buffer_at &= 0x3FFF_FFFF;
    file
}

/// 二つの状態の全ての欄が同じか (欄を一つずつ比べ、配列の比べ方の繰り返しを証明に持ち込まない)。
#[must_use]
pub fn same(left: &File, right: &File) -> bool {
    let File { flags, code, procedure, task, size, buffer, next, end_read, end_write, buffer_at, disk_at, info: [first, second, third] } = *left;
    let held = right.flags == flags && right.code == code && right.procedure == procedure && right.task == task && right.size == size && right.buffer == buffer;
    let placed = right.next == next && right.end_read == end_read && right.end_write == end_write && right.buffer_at == buffer_at && right.disk_at == disk_at;
    held && placed && right.info[0] == first && right.info[1] == second && right.info[2] == third
}
