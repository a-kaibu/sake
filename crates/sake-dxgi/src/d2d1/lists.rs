//! 描画命令の記録の物を引く。

use sake::win::ctx::Ctx;
use sake_d2d1_core::lists::{List, Listing, Lists};

use super::D2d1;
use super::object::{Object, Thing};

impl Lists for D2d1 {
    fn list(&mut self, at: u32) -> Option<&mut List> {
        let Some(Object::Owned(_, Thing::List(list))) = self.objects.kind_mut(at) else { return None };
        Some(list)
    }

    fn unpin(&mut self, at: u32) {
        // 記録を持つ呼び出し元の参照が残るので、記録は消えない。
        let _ = self.objects.release(at);
    }
}

#[flux_rs::spec(fn(&mut Ctx<D2d1>) -> Listing)]
pub(super) fn listing<'a>(ctx: &'a mut Ctx<'_, '_, D2d1>) -> Listing<'a> {
    Listing { lists: ctx.dll_mut() }
}
