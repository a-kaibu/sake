//! パイプの端の権利の性質。

use super::{Rights, Ways};

/// 権利の和はどちらの権利も持ち、どちらにも無い権利は持たない。
#[kani::proof]
#[kani::unwind(1)]
fn pipe_rights() {
    let (one, other, third) = (Rights(kani::any()), Rights(kani::any()), Rights(kani::any()));
    let both = one.with(other);
    assert!(both.has(one) && both.has(other));
    if third.0.is_power_of_two() && both.has(third) {
        assert!(one.has(third) || other.has(third));
    }
}

/// サーバーの端は流れる向きの権利だけ、クライアントの端は求めた権利と READ_ATTRIBUTES を持つ。
#[kani::proof]
#[kani::unwind(1)]
fn named_pipe_rights() {
    let (inward, outward): (bool, bool) = (kani::any(), kani::any());
    let server = Rights::served(Ways { inward, outward });
    assert_eq!((server.has(Rights::READ), server.has(Rights::WRITE)), (inward, outward));
    assert_eq!((server.has(Rights::READ_ATTRIBUTES), server.has(Rights::WRITE_ATTRIBUTES)), (inward, outward));
    let access: u32 = kani::any();
    if let Some(rights) = Rights::asked(access) {
        let all = access & 0x1200_0000 != 0;
        assert!(rights.has(Rights::READ_ATTRIBUTES));
        assert_eq!(rights.has(Rights::READ), all || access & 0x8000_0001 != 0);
        assert_eq!(rights.has(Rights::WRITE), all || access & 0x4000_0002 != 0);
        assert_eq!(rights.has(Rights::WRITE_ATTRIBUTES), all || access & 0x4000_0100 != 0);
    }
}
