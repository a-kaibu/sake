//! 資源の IDXGISurface2 の面: 説明 (GetDesc) と写し (Map・Unmap)。
//!
//! 実機 (guest/dxgisurface.golden): 面の写し方は D3D11_MAP でなく DXGI_MAP の旗で、使い方と合わない旗は DXGI が断り
//! (最後のエラーは ERROR_MOD_NOT_FOUND)、CPU の触り方と合わない旗は Direct3D 11 が断る (最後のエラーは変わらない)。

use core::convert::Infallible;

use sake_winapi::args::{ComObject, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::{Binding, Dropped};
use super::super::issuing::{held, resource};
use super::E_INVALIDARG;
use crate::cases::D3d11CoreCase;
use crate::map::{MapTarget, allowed, described, mapping};
use crate::object::Kind;
use crate::object::child::Child;
use crate::object::lookup::{self, missing};
use crate::object::parts::Memory;
use crate::resource::Shape;

/// 一歩で終わる面の方法の答え。
type Surfaced = Result<Step<Infallible, Dropped>, Halt>;

/// 面の方法を、関数 `body` の操作にする。
macro_rules! surfaces {
    ($($(#[$doc:meta])* $name:ident($args:ty) = $body:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Binding<'a>;
            type Ask = Infallible;
            type Next = Dropped;

            fn start(binding: Binding<'_>, args: Self::Args) -> Surfaced {
                $body(binding, args)
            }

            fn resume(_: Binding<'_>, _: Dropped, never: Infallible) -> Surfaced {
                match never {}
            }
        }
    )*};
}

/// 面の説明。見え方の面は、番が一つで形の同じ資源だけ。
fn describe(mut binding: Binding<'_>, (this, out): (ComObject, Va)) -> Surfaced {
    let id = binding.objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let found = if let Kind::Child(Child::View(view)) = &lookup::object_of(binding.objects, id)?.kind {
        let seen = held(binding.objects, view.resource)?;
        if seen.subs() != 1 || seen.format != view.format {
            return Err(Halt::Refused(D3d11CoreCase::ViewSurface.into()));
        }
        seen
    } else {
        resource(binding.objects, this.0)?.1
    };
    let words = described(found).ok_or_else(|| missing("面を持つ資源の形"))?;
    binding.guest.write_words(out, &words)?;
    Ok(Step::Done(Answer::new(0)))
}

/// 面の写し。
fn map(mut binding: Binding<'_>, (this, out, flags): (ComObject, Va, Flags)) -> Surfaced {
    let (_, found) = resource(binding.objects, this.0)?;
    let Some(kind) = mapping(found.usage, flags.0) else {
        return Ok(Step::Done(Answer::fail(WinError::MOD_NOT_FOUND, E_INVALIDARG)));
    };
    if found.shape == Shape::Buffer {
        return Err(Halt::Refused(D3d11CoreCase::BufferSurface.into()));
    }
    if !allowed(MapTarget { shape: found.shape, usage: found.usage, cpu: found.cpu }, kind) {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    }
    let (Memory::Guest(base), Some(part)) = (&found.memory, found.part(0)) else {
        return Err(missing("写せる資源の中身"));
    };
    binding.guest.write_words(out, &[part.level.row, base.get()])?;
    Ok(Step::Done(Answer::new(0)))
}

surfaces! {
    /// IDXGISurface::GetDesc。
    ///
    /// # 契約
    /// - 拒む: 資源でも番が一つの同じ形の見え方でもない、書けない出力先
    /// - 後: DXGI_SURFACE_DESC を書いて S_OK @test(sake_d3d11_core::object::binding::tests::mapping::a_surface_is_described_and_mapped) @test(sake::guests dxgisurface::the_default_host_matches_windows)
    DescribeSurface((ComObject, Va)) = describe;
    /// IDXGISurface::Map。
    ///
    /// # 契約
    /// - 拒む: 資源でない、バッファ、書けない出力先
    /// - 後: 使い方と合わない旗は E_INVALIDARG で最後のエラーは ERROR_MOD_NOT_FOUND。CPU の触り方と合わない旗は E_INVALIDARG。写せれば行の歩幅と番地を書いて S_OK @test(sake_d3d11_core::object::binding::tests::mapping::a_surface_is_described_and_mapped) @test(sake::guests dxgisurface::the_default_host_matches_windows)
    MapSurface((ComObject, Va, Flags)) = map;
    /// IDXGISurface::Unmap。
    ///
    /// # 契約
    /// - 拒む: 資源でない
    /// - 後: 何も変えず S_OK @test(sake_d3d11_core::object::binding::tests::mapping::a_surface_is_described_and_mapped) @test(sake::guests dxgisurface::the_default_host_matches_windows)
    UnmapSurface((ComObject,)) = |binding: Binding<'_>, (this,): (ComObject,)| {
        resource(binding.objects, this.0)?;
        Ok(Step::Done(Answer::new(0)))
    };
}
