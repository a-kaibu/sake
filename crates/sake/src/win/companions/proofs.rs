//! 動作の印の証明。

use super::{Deed, Deeds};

/// 覚えた動作だけが、した動作になる。
#[kani::proof]
#[kani::unwind(1)]
fn companion_deeds() {
    let mut deeds = Deeds(kani::any());
    let before = deeds;
    let (marked, asked): (Deed, Deed) = (kani::any(), kani::any());
    deeds.mark(marked);
    assert_eq!(deeds.done(asked), asked == marked || before.done(asked));
    assert!(!Deeds::NONE.done(asked));
    let mut unloaded = deeds;
    unloaded.unload_servers(true);
    let server = matches!(asked, Deed::WmiLocator | Deed::WmiConnection | Deed::GraphClass);
    let graph = asked == Deed::Unmeasured && deeds.done(Deed::GraphClass);
    assert_eq!(unloaded.done(asked), !server && (graph || deeds.done(asked)));
    let mut unsure = deeds;
    unsure.unload_servers(false);
    assert_eq!(
        unsure.done(asked),
        asked != Deed::GraphClass && (graph || deeds.done(asked) || asked == Deed::Unmeasured && (deeds.done(Deed::WmiLocator) || deeds.done(Deed::WmiConnection)))
    );
    let others = Deeds(kani::any());
    let marked = deeds;
    deeds.join(others);
    assert_eq!(deeds.done(asked), marked.done(asked) || others.done(asked));
}

/// 降ろすのは、工場を作っていて、名前で読み込んでも、windowscodecs に頼る DLL を読み込んでもいないときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn companion_codecs() {
    let before = Deeds(kani::any());
    let mut deeds = before;
    let (named, asked): (bool, Deed) = (kani::any(), kani::any());
    let leaves = deeds.unload_codecs(named);
    let pinned = before.done(Deed::ImagingExtension) || before.done(Deed::ImagingPhoto) || before.done(Deed::ImagingInk);
    assert_eq!(leaves, before.done(Deed::ImagingClass) && !named && !pinned);
    let gone = leaves && matches!(asked, Deed::ImagingClass | Deed::ImagingGif);
    assert_eq!(deeds.done(asked), before.done(asked) && !gone);
}
