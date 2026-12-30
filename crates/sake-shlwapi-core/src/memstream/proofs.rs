//! メモリの上の流れの、位置と長さの決まりの証明。

use super::face::{E_NOTIMPL, Face, Plain, face};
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

/// 任意の IID で、知らない答えは 5 つの IID の他だけで、別のオブジェクトは IMarshal と IAgileObject だけであること (語で比べる)。
#[kani::proof]
#[kani::unwind(1)]
fn mem_stream_faces() {
    let iid: [u8; 16] = kani::any();
    let common = 0x4600_0000_0000_00C0_0000_0000_0000_0000_u128;
    let word = u128::from_le_bytes(iid);
    let expected = if word == common || word == common | 0xC || word == 0x3D77_4400_AA00_E5AD_11CE_2A1C_0C73_3A30 {
        Face::Same
    } else if word == common | 3 || word == 0x905B_8FCA_64EE_FFC0_49E0_E9CC_94EA_2B94 {
        Face::Marshaled
    } else {
        Face::Unknown
    };
    assert!(face(&iid) == expected);
}

/// 決まった答えの関数は、Commit だけが成功すること。
#[kani::proof]
#[kani::unwind(1)]
fn mem_stream_plain() {
    assert_eq!(Plain::Commit.answer(), 0);
    refused(Plain::Revert);
    refused(Plain::LockRegion);
    refused(Plain::UnlockRegion);
}

/// `call` が E_NOTIMPL を返すこと。
fn refused(call: Plain) {
    assert_eq!(call.answer(), E_NOTIMPL);
}
