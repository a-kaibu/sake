//! 音の終端のオブジェクトの答える面の証明。Windows 実機との照合は guest/wasapidev.c の縦断試験。

use super::{Face, Thing, Wanted};

/// 任意のオブジェクトとインターフェイスで: IUnknown にはいつも答え、違う種類のオブジェクトの両方が答えるのは IUnknown だけ。他の
/// オブジェクトの参照を持つのは、集まり・終端・クライアントのサービスだけ。
#[kani::proof]
#[kani::unwind(4)]
fn wasapi_faces() {
    let (thing, other, wanted): (Thing, Thing, Wanted) = (kani::any(), kani::any(), kani::any());
    assert!(thing.face(Wanted::Unknown) != Face::Refused);
    if core::mem::discriminant(&thing) != core::mem::discriminant(&other) && thing.face(wanted) != Face::Refused && other.face(wanted) != Face::Refused {
        assert_eq!(wanted, Wanted::Unknown);
    }
    assert_eq!(thing.face(Wanted::Capture), Face::Refused);
    if thing.holds() != [None; 3] {
        assert!(matches!(thing, Thing::Collection(_) | Thing::Device(_) | Thing::Render(_) | Thing::Clock(_) | Thing::Simple(_) | Thing::Levels(_)));
    }
}
