//! ハッシュの種類と項目の受け取り先、提供者の求め、開いていないハンドルの答え。

use super::digest::Algorithm;
use super::provider::{Name, Verdict, verdict};
use super::{Bad, Room, WinError, room_for};

/// 受け取り先が NULL なら大きさだけを答え、入るときだけ書く。開いていないハンドルは 0 だけが無効な引数。任意の値。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_crypt_param_answers() {
    let (data, room, need): (u32, u32, u32) = kani::any();
    let expected = match (data, room >= need) {
        (0, _) => Room::Ask,
        (_, true) => Room::Write,
        (_, false) => Room::Short,
    };
    assert!(room_for(data, room, need) == expected);
    assert!((Bad::of(data) == Bad::Null) == (data == 0));
}

/// 番号の種類と番号は互いの逆で、値の長さは MD5 が 16、SHA-1 が 20。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_crypt_algorithms() {
    let id: u32 = kani::any();
    match Algorithm::of(id) {
        Some(algorithm) => {
            assert!(algorithm.id() == id);
            assert!(algorithm.size() == if id == 0x8003 { 16 } else { 20 });
        }
        None => assert!(id != 0x8003 && id != 0x8004),
    }
}

/// 開くのは名前の無い PROV_RSA_FULL の CRYPT_VERIFYCONTEXT だけで、断る組のエラーは測った表の通り。任意の種類と旗。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_crypt_verdicts() {
    const VERIFY: u32 = 0xF000_0000;
    let (kind, flags): (u32, u32) = kani::any();
    let plain = flags == 0 || flags == VERIFY;
    let default = match (kind, flags) {
        (1, VERIFY) => Some(Verdict::Open),
        (1, 0xF000_0001) => Some(Verdict::BadFlags),
        (22, _) if plain => Some(Verdict::Refuse(WinError::PROV_TYPE_NOT_DEF)),
        (_, VERIFY) if kind == 0 || kind > 999 => Some(Verdict::Refuse(WinError::BAD_PROV_TYPE)),
        _ => None,
    };
    assert!(verdict(Name::Default, kind, flags) == default);
    let absent = Some(Verdict::Refuse(WinError::KEYSET_NOT_DEF));
    assert!(verdict(Name::Intel, kind, flags) == absent.filter(|_| kind == 22 && plain));
    assert!(verdict(Name::Absent, kind, flags) == absent.filter(|_| kind == 1 && flags == VERIFY));
}
