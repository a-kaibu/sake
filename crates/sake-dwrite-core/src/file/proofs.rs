//! 書体のファイルの鍵と形式の証明。

use super::{file_kind, key_of, read_key};

/// 鍵は時刻と 0 で終わる並びのときだけ読め、時刻がそのまま。
#[kani::proof]
#[kani::unwind(19)]
fn dwrite_file_keys() {
    let key: [u8; 12] = kani::any();
    let size: usize = kani::any();
    kani::assume(size <= key.len());
    let read = read_key(&key[..size]);
    let ends = size >= 10 && size % 2 == 0 && key[size - 2] == 0 && key[size - 1] == 0;
    assert_eq!(read.is_some(), ends);
    if let Some((time, path)) = read {
        assert_eq!(time.to_le_bytes(), key[..8]);
        assert_eq!(path.len() >= 17, key[8] == b'*' && key[9] == 0);
    }
}

/// 置き場所の外の道筋の鍵は、時刻と道筋に戻る。
#[kani::proof]
#[kani::unwind(19)]
fn dwrite_written_keys() {
    let time: u64 = kani::any();
    let written = key_of(time, "D:");
    assert!(read_key(&written).is_some_and(|(back, path)| back == time && path == [0x44, 0x3A]));
}

/// どの種類の実体も、集まりの実体 (2) だけが集まりのファイル (3)、他は一つの書体のファイル (2)。
#[kani::proof]
#[kani::unwind(1)]
fn dwrite_file_kinds() {
    let face: u32 = kani::any();
    assert_eq!(file_kind(face), if face == 2 { 3 } else { 2 });
}
