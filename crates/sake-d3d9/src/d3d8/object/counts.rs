//! Direct3D 8 のオブジェクトの表の、参照と留めの数え方への渡し方。数え方は [`sake_d3d9_core::common::lives`]。

use kome::Resource;

use super::super::D3d8;
use crate::counts::Counted;
pub(in crate::d3d8) use crate::counts::{pin, retain, unpin};
use crate::d3d8::cases::D3d8Case;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::state;
use sake_d3d9_core::common::lives::{Counts, Link, Objects, Refused, Remains};

impl Objects for D3d8 {
    type Memory = Va;

    fn life(&self, this: u32) -> Option<(Counts, Link)> {
        self.objects.life(this)
    }

    fn count(&mut self, this: u32, counts: Counts) {
        self.objects.count(this, counts);
    }

    fn take(&mut self, this: u32) -> Result<Remains<Va>, Refused> {
        self.objects.take(this)
    }
}

impl Counted for D3d8 {
    fn stopped(api: &'static str, refused: Refused) -> End {
        match refused {
            Refused::Missing => unsupported(api, D3d8Case::NotDirect3dObject),
            Refused::Full => End::Limit(Resource::Objects),
            Refused::NotPinned => state("留めていない Direct3D 8 のオブジェクト"),
            Refused::Lent => state("Direct3D 8 の面は DC を貸さない"),
            Refused::Broken(why) => state(why),
        }
    }
}

#[cfg(test)]
mod tests;
