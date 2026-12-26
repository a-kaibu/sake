//! 鍵の組。

use sake_cng_core::Hash;

use super::{Denied, Generation, RsaPrivate, Signing, Spec, sign_flags};
use crate::key::Refused;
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
