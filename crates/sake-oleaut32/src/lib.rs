//! oleaut32 の関数と、その状態。

use sake_gdi32::Gdi;
use sake_save::Save;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::leaf::Continues;
use sake::win::api::api;
use sake::win::step::Calling;
use sake_oleaut32_core::safearray::make;

#[cfg(flux)]
extern crate flux_core;

mod answer;
mod bstr;
mod errinfo;
mod needs;
mod parse;
mod picture;
mod safearray;
mod variant;
mod work;

/// oleaut32 の状態 (プロセスの [`sake::win::Windows`] の一部)。
#[derive(Debug, Default, Save)]
pub struct Oleaut32 {
    pub(crate) pictures: picture::Pictures,
}

impl Continues for Oleaut32 {
    #[flux_rs::spec(fn(&mut Ctx<Oleaut32>, work::Errand, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    fn returned(ctx: &mut Ctx<'_, '_, Self>, next: work::Errand, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        work::returned(ctx, next, result, contents)
    }
}

sake::win::leaf::leaf!(Oleaut32, Oleaut32, continues work::Errand, over Gdi, interfaces &picture::INTERFACES);

/// SAFEARRAY を作る関数。処理は sake-oleaut32-core。
static MAKERS: [sake::win::api::Api; 6] = [
    api!(Oleaut32, "SafeArrayAllocData", narrow pure(calling) make::safe_array_alloc_data::<Calling<'_, '_>>),
    api!(Oleaut32, "SafeArrayAllocDescriptor", narrow pure(calling) make::safe_array_alloc_descriptor::<Calling<'_, '_>>),
    api!(Oleaut32, "SafeArrayAllocDescriptorEx", narrow pure(calling) make::safe_array_alloc_descriptor_ex::<Calling<'_, '_>>),
    api!(Oleaut32, "SafeArrayCreate", narrow pure(calling) make::safe_array_create::<Calling<'_, '_>>),
    api!(Oleaut32, "SafeArrayCreateEx", narrow pure(calling) make::safe_array_create_ex::<Calling<'_, '_>>),
    api!(Oleaut32, "SafeArrayCreateVector", narrow pure(calling) make::safe_array_create_vector::<Calling<'_, '_>>),
];

/// 作る関数が借りる、メモリとヒープ。
const fn calling<'a, 'e>(ctx: &'a mut Ctx<'_, 'e, Oleaut32>) -> Calling<'a, 'e> {
    ctx.calling()
}

/// この DLL の関数の表。src/ の下の `static APIS` を全て並べる。
pub(crate) static TABLES: &[&[sake::win::api::Api]] = &[
    &bstr::APIS,
    &errinfo::APIS,
    &parse::APIS,
    &picture::APIS,
    &safearray::access::APIS,
    &safearray::copy::APIS,
    &MAKERS,
    &safearray::redim::APIS,
    &safearray::release::APIS,
    &variant::APIS,
    &variant::change::APIS,
    &variant::change::compare::APIS,
    &variant::change::math::APIS,
    &variant::change::string::APIS,
];

impl sake::win::ctx::SetsLastError for Oleaut32 {}
