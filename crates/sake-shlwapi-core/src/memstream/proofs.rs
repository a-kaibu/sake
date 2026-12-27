//! メモリの上の流れの、位置と長さの決まりの証明。

use super::{Asked, Cursor, STG_E_INVALIDFUNCTION, STG_E_INVALIDPARAMETER, Seek};

/// 任意の位置・長さ・移動・起点で、動いた先が起点と符号付きの移動の和で、0 から 0x7FFFFFFF の外と知らない起点だけを拒むこと。
#[kani::proof]
#[kani::unwind(1)]
fn mem_stream_seek() {
    let (position, length, by, origin): (u32, u32, u32, u32) = kani::any();
    let answer = Cursor { position, length }.sought(Seek { by, origin });
    if origin > 2 {
        assert_eq!(answer, Err(STG_E_INVALIDPARAMETER));
        return;
    }
    let start = if origin == 0 { 0 } else if origin == 1 { position } else { length };
    let to = i64::from(start) + i64::from(by as i32);
    match answer {
        Ok(at) => assert!(i64::from(at) == to && at <= 0x7FFF_FFFF),
        Err(code) => assert!(code == STG_E_INVALIDFUNCTION && !(0..=0x7FFF_FFFF).contains(&to)),
    }
}

/// 任意の位置・長さ・数で、読む範囲は中身に収まり、書いた後の長さは縮まず、数が 0 なら変わらず、書いた終わりを含むこと。
#[kani::proof]
#[kani::unwind(1)]
fn mem_stream_spans() {
    let (position, length, count): (u32, u32, u32) = kani::any();
    let got = Cursor { position, length }.readable(count);
    assert!(Cursor { position, length }.read(count) == Cursor { position: position + got, length });
    assert!(got <= count && (got == 0 || u64::from(position) + u64::from(got) <= u64::from(length)));
    assert!(got == count || u64::from(position) + u64::from(got) >= u64::from(length));
    let end = u64::from(position) + u64::from(count);
    match (Cursor { position, length }).written(count) {
        None => assert!(end > 0x7FFF_FFFF),
        Some(Cursor { position: at, length: long }) => {
            assert!(u64::from(at) == end && long >= length);
            assert_eq!(long, if count == 0 { length } else { length.max(at) });
        }
    }
}

/// 任意の位置・長さ・64 ビットの数で、写す数が頼んだ数と残りの小さい方で、長さを越えた位置から 0 でない数を頼んだときだけ拒むこと。
#[kani::proof]
#[kani::unwind(1)]
fn mem_stream_copies() {
    let (position, length, count, above): (u32, u32, u32, u32) = kani::any();
    let asked = u64::from(above) << 32 | u64::from(count);
    match (Cursor { position, length }).copyable(Asked { count, above }) {
        None => assert!(asked != 0 && position > length),
        Some(got) if asked == 0 => assert_eq!(got, 0),
        Some(got) => {
            assert!(position <= length);
            assert_eq!(u64::from(got), asked.min(u64::from(length - position)));
        }
    }
}
