//! DirectWrite のオブジェクトの種類と面。参照の数は [`crate::win::ole32::shared::SharedObjects`] が数える。

use super::format::Format;
use super::params::Params;
use super::vtables;
use crate::win::ole32::com::Interface;

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Face {
    /// 自分のインターフェイス (全ての版で一つのポインタ)。
    Main,
    /// 別のポインタの IUnknown (工場と形式)。
    Unknown,
}

/// オブジェクトの種類と状態。
#[derive(Debug)]
pub(super) enum Kind {
    /// IDWriteFactory。
    Factory {
        /// 作って放していない形式の数。1 以上の間は、形式が合わせて一つ、工場の参照を持つ (guest/dwowner.golden)。
        formats: u32,
    },
    /// IDWriteTextFormat。
    Format(Format),
    /// IDWriteRenderingParams。
    Params(Params),
    /// IDWriteNumberSubstitution。
    Substitution,
}

/// `kind` のオブジェクトの `face` の仮想関数の表。
///
/// # 契約
/// - 後: 種類と面ごとの表。別のポインタの IUnknown を持たない種類は、どの面も自分のインターフェイスの表 @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows) @test(sake::guests dwparams::the_default_host_matches_windows)
pub(super) const fn interface(kind: &Kind, face: Face) -> &'static Interface {
    match (kind, face) {
        (Kind::Factory { .. }, Face::Main) => &vtables::IDWRITEFACTORY7,
        (Kind::Factory { .. }, Face::Unknown) => &vtables::IDWRITEFACTORY_UNKNOWN,
        (Kind::Format(_), Face::Main) => &vtables::IDWRITETEXTFORMAT3,
        (Kind::Format(_), Face::Unknown) => &vtables::IDWRITETEXTFORMAT_UNKNOWN,
        (Kind::Params(_), Face::Main | Face::Unknown) => &vtables::IDWRITERENDERINGPARAMS3,
        (Kind::Substitution, Face::Main | Face::Unknown) => &vtables::IDWRITENUMBERSUBSTITUTION,
    }
}
