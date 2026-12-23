//! ole32 の実装の Kani ハーネス。対象の関数と入力の範囲は docs/proofs.tsv。

use super::com::{Released, added, released};
use super::flow::{block_bytes, readable, sought};
use super::stream::{Still, refused, status, still};

/// IUnknown::Release の参照の数え方: 任意の u32 の参照の数で、0 は拒み、1 は最後、他は一つ減らした残り。
#[kani::proof]
#[kani::unwind(1)]
fn ole_release_count() {
    let refs: u32 = kani::any();
    match released(refs) {
        None => assert_eq!(refs, 0),
        Some(Released::Last) => assert_eq!(refs, 1),
        Some(Released::Left(left)) => {
            assert!(refs >= 2);
            assert_eq!(left.get(), refs - 1);
        }
    }
}

/// IUnknown::AddRef の数え方: 任意の u32 の参照の数で、上限だけを拒み、足した一つを放すと元の数に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn ole_reference_added() {
    let refs: u32 = kani::any();
    match added(refs) {
        None => assert_eq!(refs, u32::MAX),
        Some(more) => match released(more) {
            Some(Released::Left(left)) => assert_eq!(left.get(), refs),
            Some(Released::Last) => assert_eq!(refs, 0),
            None => unreachable!(),
        },
    }
}

/// 流れの読めるバイト数と、動かした後の位置: 任意の位置・大きさ・頼まれた数・起点・移動量で、読む所は終わりを越えず、動いた位置は
/// 64 ビットで足した値と同じで、表せない位置と知らない起点だけを拒む。
#[kani::proof]
#[kani::unwind(1)]
fn ole_stream_places() {
    let (at, size, count, by, origin): (u32, u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any(), kani::any());
    let len = readable(at, size, count);
    assert!(len <= count);
    assert!(len == 0 || u64::from(at) + u64::from(len) <= u64::from(size));
    assert!(len == count || u64::from(at) + u64::from(len) >= u64::from(size));
    let base = match origin {
        0 => 0,
        1 => at,
        2 => size,
        3.. => {
            assert_eq!(sought(origin, by, at, size), None);
            return;
        }
    };
    let to = i64::from(base) + i64::from(by.cast_signed());
    match sought(origin, by, at, size) {
        Some(moved) => assert_eq!(i64::from(moved), to),
        None => assert!(to < 0 || to > i64::from(u32::MAX)),
    }
}

/// STATSTG: 任意の大きさで、種類と大きさの語の他は全て 0。
#[kani::proof]
#[kani::unwind(73)]
fn ole_stream_status() {
    let size: u32 = kani::any();
    let words = status(size);
    let mut index = 0;
    while index < words.len() {
        let expected = match index {
            4 => 2,
            8..=11 => size.to_le_bytes()[index - 8],
            _ => 0,
        };
        assert_eq!(words[index], expected);
        index += 1;
    }
}

/// 流れの関数の決まった答え: 任意の番地で NULL だけを E_INVALIDARG で断り、任意の大きさでブロックは 1 バイト以上のちょうどの大きさ、
/// 状態に触れない四つの方法は二つの答えのどちらか。
#[kani::proof]
#[kani::unwind(1)]
fn ole_stream_answers() {
    let (pointer, size): (u32, u32) = (kani::any(), kani::any());
    match refused(pointer) {
        Some(answer) => assert!(pointer == 0 && answer == 0x8007_0057),
        None => assert!(pointer != 0),
    }
    assert!(block_bytes(size) == size || (size == 0 && block_bytes(size) == 1));
    assert_eq!((still(Still::Commit), still(Still::Revert)), (0, 0));
    assert_eq!((still(Still::LockRegion), still(Still::UnlockRegion)), (0x8003_0001, 0x8003_0001));
}
