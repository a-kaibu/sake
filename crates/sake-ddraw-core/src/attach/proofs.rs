//! 面に付ける組の証明。

use super::{Role, Shape};
use crate::faces::SurfaceVersion;

/// 面に付ける組: 任意の種類と大きさの二つの面で、付けられるかは向きに依らず、IDirectDrawSurface7 で付けられる組は前の版でも付けられ、間柄が輪なら輪は両向き、輪でなければどちらから見ても輪でない。
/// IDirectDrawSurface7 で付く組は、必ず一方から見て深度の面が付く。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_attached_kinds() {
    let any = || Shape { texture: kani::any(), depth: kani::any(), size: (kani::any(), kani::any()) };
    let (onto, held) = (any(), any());
    let version = kani::any::<SurfaceVersion>();
    assert_eq!(onto.takes(held, version), held.takes(onto, version));
    assert_eq!(onto.role(held) == Role::Ring, held.role(onto) == Role::Ring);
    assert_eq!(onto.role(held) == Role::Ring, (onto.texture, onto.depth) == (held.texture, held.depth));
    if onto.takes(held, SurfaceVersion::Seventh) {
        assert!(onto.takes(held, version));
        assert!((onto.role(held) == Role::Depth) != (held.role(onto) == Role::Depth));
    }
    if version != SurfaceVersion::Seventh {
        assert!(onto.takes(held, version) || onto.size != held.size);
    }
}
