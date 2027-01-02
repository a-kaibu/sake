//! 途中の続き。役割ごとの段。

use sake_save::Save;

use super::{activation, apply, closing, discard, gathering, icon, modeless, opening, placing, pagelist, posted, premature, stepping, switching, tabicon};

/// 途中の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// [`gathering`] の段。
    Gathering(gathering::Stage),
    /// [`opening`] の段。
    Opening(opening::Stage),
    /// [`placing`] の段。
    Placing(placing::Stage),
    /// [`activation`] の段。
    Activation(activation::Stage),
    /// [`closing`] の段。
    Closing(closing::Stage),
    /// [`apply`] の段。
    Apply(apply::Stage),
    /// [`switching`] の段。
    Switching(switching::Stage),
    /// [`stepping`] の段。
    Stepping(stepping::Stage),
    /// [`premature`] の段。
    Premature(premature::Stage),
    /// [`posted`] の段。
    Posted(posted::Stage),
    /// [`pagelist`] の段。
    Pages(pagelist::Stage),
    /// [`discard`] の段。
    Discard(discard::Stage),
    /// [`icon`] の段。
    Icon(icon::Stage),
    /// [`tabicon`] の段。
    PageIcon(tabicon::Stage),
    /// [`modeless`] の段。
    Modeless(modeless::Stage),
}

macro_rules! from_stage {
    ($($variant:ident($stage:ty)),+) => {$(
        impl From<$stage> for Next {
            fn from(stage: $stage) -> Self {
                Self::$variant(stage)
            }
        }
    )+};
}

from_stage!(Gathering(gathering::Stage), Opening(opening::Stage), Placing(placing::Stage), Activation(activation::Stage), Closing(closing::Stage), Apply(apply::Stage), Switching(switching::Stage), Stepping(stepping::Stage), Premature(premature::Stage), Posted(posted::Stage), Pages(pagelist::Stage), Discard(discard::Stage), Icon(icon::Stage), PageIcon(tabicon::Stage), Modeless(modeless::Stage));
