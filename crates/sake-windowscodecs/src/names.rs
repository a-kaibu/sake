//! メタデータの名前の並び (IWICMetadataQueryReader::GetEnumerator の IEnumString)。
//!
//! 全て Windows 実機 (guest/wicmeta.golden・guest/wicholds.golden・guest/wickinds.golden) で測った。
//! - 並びは読み手と同じく、デコーダーの参照を一つ持つ。Clone で作った並びは、放してもその参照を減らさない (guest/wicclear.golden)。
//! - 塊の名前は `/名前`、同じ種類の二つ目からは `/[1]名前`。値の名前は `/言葉`・`/{str=…}`・`/{ushort=…}`・`/{}`。
//! - 読めない塊に当たれば、数は書かずにその答えで止まり、そこから先へは進めない。

use sake_windowscodecs_core::object::releasing;
use super::Windowscodecs;
pub(crate) use sake_windowscodecs_core::metadata::state::Listing;
use super::reader::listings;

mod duplicated;
mod walked;
use sake_windowscodecs_core::metadata::calls;
use sake_windowscodecs_core::metadata::duplicate::CloneListing;
use sake_windowscodecs_core::metadata::listing::NextNames;
use duplicated::enumerations;
use super::cases::WindowscodecsCase;
use super::objects::{Object, made, object, releasing, retain, counting};
use sake_windowscodecs_core::object::calls as unknown;
use sake::end::End;
use sake::win::api::{Dll, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};

/// IEnumString。並びは objidl.h の宣言の順。
pub static IENUMSTRING: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IEnumString",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", step(counting) unknown::QueryInterface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", pure(counting) unknown::add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", step(releasing) releasing::Release)),
        Slot::Api(api!(Windowscodecs, "IEnumString::Next", step(counting) NextNames)),
        Slot::Api(api!(Windowscodecs, "IEnumString::Skip", pure(listings) calls::skip)),
        Slot::Api(api!(Windowscodecs, "IEnumString::Reset", pure(listings) calls::reset)),
        Slot::Api(api!(Windowscodecs, "IEnumString::Clone", step(enumerations) CloneListing)),
    ],
};

/// `this` の名前の並び。
///
/// # 契約
/// - 拒む: 並びのポインタでなければ `NotWicObject` で止まる
/// - 後: 並びの写し @test(sake::guests wicmeta::the_default_host_matches_windows)
fn listing_at(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Listing, End> {
    if let Object::Names(listing) = object(ctx, api, this)? { Ok(listing.clone()) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}
