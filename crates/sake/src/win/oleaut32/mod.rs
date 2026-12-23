//! oleaut32 の関数と、その状態。

mod answer;
pub(super) mod bstr;
pub mod cases;
pub(super) mod errinfo;
mod needs;
mod object;
pub(super) mod picture;
pub(super) mod safearray;
pub(super) mod variant;
pub(super) mod work;

/// oleaut32 の状態 (プロセスの [`crate::win::Windows`] の一部)。
#[derive(Debug, Default)]
pub struct Oleaut32 {
    pub(in crate::win) pictures: picture::Pictures,
    pub(in crate::win) errors: errinfo::Errors,
}

impl crate::win::ctx::DllState for Oleaut32 {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.oleaut32, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.oleaut32
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Oleaut32`] の [`crate::win::api::Dll::tables`])。win/oleaut32/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 12] = [
    &bstr::APIS,
    &errinfo::APIS,
    &picture::APIS,
    &safearray::access::APIS,
    &safearray::copy::APIS,
    &safearray::make::APIS,
    &safearray::redim::APIS,
    &safearray::release::APIS,
    &variant::APIS,
    &variant::change::APIS,
    &variant::change::math::APIS,
    &variant::change::string::APIS,
];

impl crate::win::ctx::SetsLastError for Oleaut32 {}
