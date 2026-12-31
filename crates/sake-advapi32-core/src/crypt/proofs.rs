//! ハッシュの種類と値の受け取り先、提供者の求めの答え。

use super::digest::Algorithm;
use super::provider::{Name, Suite, Verdict, verdict};
use super::{Room, Sizes, room_for};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;

/// 受け取り先が NULL なら大きさだけを答え、入るときだけ書く。任意の値。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_crypt_param_answers() {
    let (data, held, need): (u32, u32, u32) = kani::any();
    let expected = match (data, held >= need) {
        (0, _) => Room::Ask,
        (_, true) => Room::Write,
        (_, false) => Room::Short,
    };
    assert!(room_for(Va::new(data), Sizes { held, need }) == expected);
}

/// 番号の種類と番号は互いの逆で、値の長さは MD5 が 16、SHA-1 が 20、SHA-2 は 32・48・64。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_crypt_algorithms() {
    let id: u32 = kani::any();
    match Algorithm::of(id) {
        Some(algorithm) => {
            assert!(algorithm.id() == id);
            let size = match id {
                0x8003 => 16,
                0x8004 => 20,
                0x800C => 32,
                0x800D => 48,
                _ => 64,
            };
            assert!(algorithm.size() == size);
        }
        None => assert!(!matches!(id, 0x8003 | 0x8004 | 0x800C..=0x800E)),
    }
}

/// SHA-2 を持つのは RSA_AES の提供者だけで、鍵が長すぎると断るのは Base の提供者の 1024 ビットより長い鍵交換の鍵だけ。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_crypt_suites() {
    let (algorithm, bits): (u32, u32) = kani::any();
    assert!(Suite::Base.too_long(algorithm, bits) == (algorithm == 0xA400 && bits > 1024));
    assert!(!Suite::Aes.too_long(algorithm, bits) && !Suite::Strong.too_long(algorithm, bits));
    let id: u32 = kani::any();
    if let Some(algorithm) = Algorithm::of(id) {
        assert!(Suite::Aes.hashes(algorithm));
        assert!(Suite::Strong.hashes(algorithm) == (id < 0x800C));
    }
}

/// 名前の無い求めで開くのは PROV_RSA_FULL と PROV_RSA_AES の CRYPT_VERIFYCONTEXT だけで、断る組のエラーは測った表の通り。任意の種類と旗。
#[kani::proof]
#[kani::unwind(1)]
fn advapi_crypt_verdicts() {
    const VERIFY: u32 = 0xF000_0000;
    const SILENT: u32 = 0xF000_0040;
    let (kind, flags): (u32, u32) = kani::any();
    let plain = flags == 0 || flags == VERIFY;
    let default = match (kind, flags) {
        (1, VERIFY | SILENT) => Some(Verdict::Open(Suite::Strong)),
        (24, VERIFY | SILENT) => Some(Verdict::Open(Suite::Aes)),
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
