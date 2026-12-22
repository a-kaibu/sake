//! フィルタグラフの IID の表の Kani の証明。

use super::{Face, IID_IDIRECTSOUND, IID_IFILTERGRAPH, IID_IGRAPHBUILDER, IID_IMEDIACONTROL, Wanted, wanted};
use crate::win::ole32::com::IID_IUNKNOWN;

/// 測った五つの IID だけに答え、他の全ての IID は止まる。
#[kani::proof]
#[kani::unwind(17)]
fn quartz_wanted() {
    let iid: [u8; 16] = kani::any();
    let known = [
        (IID_IGRAPHBUILDER, Wanted::Face(Face::Builder)),
        (IID_IFILTERGRAPH, Wanted::Face(Face::Builder)),
        (IID_IMEDIACONTROL, Wanted::Face(Face::Control)),
        (IID_IUNKNOWN, Wanted::Face(Face::Unknown)),
        (IID_IDIRECTSOUND, Wanted::Refused),
    ];
    let mut expected = None;
    for (guid, answer) in known {
        if guid == iid {
            assert!(expected.is_none());
            expected = Some(answer);
        }
    }
    assert_eq!(wanted(iid).ok(), expected);
}
