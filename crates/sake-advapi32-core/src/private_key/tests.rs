//! 鍵の組。

use proptest::prelude::*;

use sake_cng_core::Hash;

use super::{Denied, Generation, Plan, RsaPrivate, Signing, Spec, sign_flags};
use crate::key::{Param, Refused};
use crate::public_key::{Export, Signed};

#[test]
fn requests_follow_the_flags() {
    let plan = |algorithm, flags| Generation { algorithm, flags }.plan().map(|plan| plan.spec);
    assert_eq!(plan(1, 0), Ok(Spec::Exchange));
    assert_eq!(plan(0x2400, 1), Ok(Spec::Signature));
    assert_eq!(plan(0x8003, 0), Err(Denied::Refused(Refused::Algorithm)));
    assert_eq!(plan(2, 2), Err(Denied::Silent));
    for bits in [376, 388] {
        assert_eq!(plan(2, bits << 16), Err(Denied::Refused(Refused::Flags)));
    }
    assert_eq!(Spec::of(3), None);
    assert_eq!(sign_flags(0x1234), Err(Refused::Flags));
}

#[test]
fn a_made_key_signs_what_it_verifies() -> Result<(), Refused> {
    let Ok(plan) = (Generation { algorithm: 2, flags: 1 | 512 << 16 }).plan() else { return Err(Refused::Flags) };
    let made = RsaPrivate::generate(plan, [7; 32]);
    assert_eq!(made, RsaPrivate::generate(plan, [7; 32]));
    let key = made.ok_or(Refused::Unmeasured)?;
    let digest = [3; 20];
    let public = key.public().ok_or(Refused::Unmeasured)?;
    for flags in [0, 1] {
        let signature = key.sign(Signing { named: Hash::Sha1, digest: &digest, flags })?;
        assert_eq!(Some(signature.len()), key.size());
        assert_eq!(public.verify(Signed { named: Hash::Sha1, digest: &digest, signature: &signature, flags }), Ok(true));
    }
    assert_eq!(key.blob()?.len(), 20 + 64 + 32 * 5 + 64);
    let private = Export { kind: 7, flags: 0 };
    assert_eq!((key.export(private)?, key.left_behind(private)), (key.blob()?, None));
    assert_eq!(key.export(Export { kind: 6, flags: 0 })?, public.blob());
    Ok(())
}

/// 名のある値を多めに選ぶ、どれでもよい値。
fn known(values: &'static [u32]) -> impl Strategy<Value = u32> {
    prop_oneof![6 => prop::sample::select(values), 1 => any::<u32>()]
}

/// 作る鍵。長さは 384 から 512 の 8 の倍数。
fn plan() -> impl Strategy<Value = Plan> {
    (any::<bool>(), 48u32..=64, any::<bool>()).prop_map(|(exchange, bytes, exportable)| Plan { spec: if exchange { Spec::Exchange } else { Spec::Signature }, bits: bytes << 3, exportable })
}

proptest! {
    /// 作れる形は、測った番号と旗の組で、長さが 384 から 16384 の 8 の倍数のものだけ。断る理由は番号、旗、長さの順に決まる。
    #[test]
    fn plans_follow_the_request(algorithm in known(&[0, 1, 2, 3, 0x2400, 0x8003, 0xA400]), low in prop_oneof![6 => prop::sample::select(vec![0u32, 1, 2, 0x100]), 1 => 0u32..0x1_0000], bits in prop_oneof![1 => Just(0u32), 4 => (40u32..2100).prop_map(|bytes| bytes << 3), 1 => 0u32..0x1_0000]) {
        let made = Generation { algorithm, flags: bits << 16 | low }.plan();
        let wanted = match (algorithm, low) {
            (0 | 3 | 0x8003, _) => Err(Denied::Refused(Refused::Algorithm)),
            (1 | 2 | 0x2400 | 0xA400, 2) => Err(Denied::Silent),
            (1 | 2 | 0x2400 | 0xA400, 0 | 1) if bits == 0 || bits.is_multiple_of(8) && (384..=16_384).contains(&bits) => {
                let spec = if [1, 0xA400].contains(&algorithm) { Spec::Exchange } else { Spec::Signature };
                Ok(Plan { spec, bits: if bits == 0 { 1024 } else { bits }, exportable: low == 1 })
            }
            (1 | 2 | 0x2400 | 0xA400, 0 | 1 | 0x100) => Err(Denied::Refused(Refused::Flags)),
            _ => Err(Denied::Refused(Refused::Unmeasured)),
        };
        prop_assert_eq!(made, wanted);
    }

    /// 署名の旗は 0 (DigestInfo を付ける) と CRYPT_NOHASHOID (付けない) だけが通る。
    #[test]
    fn only_the_known_sign_flags_pass(flags in known(&[0, 1, 0x1234])) {
        let answer = sign_flags(flags);
        prop_assert_eq!(answer.ok(), (flags <= 1).then_some(flags == 0));
        prop_assert_eq!(answer == Err(Refused::Flags), flags == 0x1234);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// どの種から作った鍵でも、署名は同じ旗で自分の公開鍵に確かめられ、一ビット違えば確かめられない。
    /// 公開鍵は作る形のとおりで、書き出す並びは取り出せる鍵だけが秘密を渡す。
    #[test]
    fn a_made_key_keeps_its_plan(plan in plan(), seed in any::<[u8; 32]>(), digest in any::<[u8; 20]>(), bare in 0u32..2, flip in 0usize..384) {
        let failed = |refused: Refused| TestCaseError::fail(format!("{refused:?}"));
        let key = RsaPrivate::generate(plan, seed).ok_or_else(|| failed(Refused::Unmeasured))?;
        let public = key.public().ok_or_else(|| failed(Refused::Unmeasured))?;
        let size = usize::try_from(plan.bits >> 3)?;
        prop_assert_eq!((public.bits, public.modulus.len(), key.size()), (plan.bits, size, Some(size)));
        prop_assert_eq!(public.algorithm, if plan.spec == Spec::Exchange { 0xA400 } else { 0x2400 });
        prop_assert!(public.modulus.last().is_some_and(|top| *top >= 0x80));

        let mut signature = key.sign(Signing { named: Hash::Sha1, digest: &digest, flags: bare }).map_err(failed)?;
        let signed = |signature: &[u8], flags| public.verify(Signed { named: Hash::Sha1, digest: &digest, signature, flags });
        prop_assert_eq!(signed(&signature, bare), Ok(true));
        prop_assert_eq!(signed(&signature, 0), Ok(true));
        prop_assert_eq!(signed(&signature, 1), Ok(bare == 1));
        prop_assert_eq!(signed(&signature, 0x1234), Err(Refused::Flags));
        prop_assert_eq!(signed(&signature, 2), Err(Refused::Unmeasured));
        if let Some(byte) = signature.get_mut(flip >> 3) {
            *byte ^= 1 << (flip & 7);
        }
        prop_assert_ne!(signed(&signature, 0), Ok(true));

        for which in 0..12 {
            let wanted = if which == 6 && plan.exportable { Param::Value(vec![0x3F, 0, 0, 0]) } else { public.param(which) };
            prop_assert_eq!(key.param(which), wanted);
        }
        for (kind, flags) in [(6, 0), (7, 0), (99, 0), (6, 0x1234), (7, 0x1234), (7, 1)] {
            let request = Export { kind, flags };
            let wanted = match (kind, flags) {
                (_, 0x1234) => Err(Refused::Flags),
                (6, 0) => Ok(public.blob()),
                (7, 0) if plan.exportable => key.blob(),
                (7 | 99, 0) => Err(Refused::KeyState),
                _ => Err(Refused::Unmeasured),
            };
            prop_assert_eq!(key.export(request), wanted);
            // 断られた秘密の鍵は、並びの頭 (種類 7、版 2) だけを出力先に残す。
            prop_assert_eq!(key.left_behind(request), (kind == 7 && flags == 0 && !plan.exportable).then_some([7, 2, 0, 0]));
        }
        prop_assert_eq!(key.blob().is_ok(), plan.exportable);
    }
}
