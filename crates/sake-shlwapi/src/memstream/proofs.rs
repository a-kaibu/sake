//! 流れの、IID と決まった答えの証明。

use super::{E_NOTIMPL, Face, Plain, face};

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
