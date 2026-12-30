//! Direct3D 10 の資源の Map と Unmap。

use core::convert::Infallible;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, Flags, Index, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::{Binding, Dropped};
use super::super::issuing::resource;
use super::{E_INVALIDARG, located};
use crate::resource::Shape;

/// 一歩で終わる方法の答え。
type Ten = Result<Step<Infallible, Dropped>, Halt>;

/// 資源 `this` の番を写し、`out` へ、写せれば番地と歩幅の先頭を形の数の語だけ、写せなければ 0 を書く。
fn mapped(mut binding: Binding<'_>, this: ComObject, asked: (u32, u32, u32), out: Va) -> Ten {
    let found = resource(binding.objects, this.0)?.1;
    let count = match found.shape {
        Shape::Buffer | Shape::Line => 1,
        Shape::Plane => 2,
        Shape::Volume => 3,
    };
    let words = located(found, asked)?;
    let taken: Vec<u32> = words.absent_default(Absent::Declined).into_iter().take(count).collect();
    binding.guest.write_words(out, &taken)?;
    Ok(Step::Done(Answer::new(if words.is_some() { 0 } else { E_INVALIDARG })))
}

/// 資源でなければ止まり、何も変えない。
fn unmapped(binding: Binding<'_>, this: ComObject) -> Ten {
    resource(binding.objects, this.0)?;
    Ok(Step::Done(Answer::new(0)))
}

/// D3D10 の写しの方法を、関数 `body` の操作にする。
macro_rules! tens {
    ($($(#[$doc:meta])* $name:ident($args:ty) = $body:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Binding<'a>;
            type Ask = Infallible;
            type Next = Dropped;

            fn start(binding: Binding<'_>, args: Self::Args) -> Ten {
                $body(binding, args)
            }

            fn resume(_: Binding<'_>, _: Dropped, never: Infallible) -> Ten {
                match never {}
            }
        }
    )*};
}

tens! {
    /// ID3D10Buffer::Map。
    ///
    /// # 契約
    /// - 拒む: 資源でない、DO_NOT_WAIT を付けた STAGING の写し、書けない出力先
    /// - 後: 写せれば番地を書いて S_OK、写せなければ 0 を書いて E_INVALIDARG @test(sake_d3d11_core::object::binding::tests::mapping::a_dynamic_buffer_is_mapped) @test(sake::guests d3d10res::the_default_host_matches_windows)
    MapBuffer10((ComObject, ValueType, Flags, Va)) = |binding: Binding<'_>, (this, kind, flags, out): (ComObject, ValueType, Flags, Va)| mapped(binding, this, (0, kind.0, flags.0), out);
    /// ID3D10Texture1D::Map。
    ///
    /// # 契約
    /// - 拒む: ID3D10Buffer の Map と同じ
    /// - 後: 写せれば番地を書いて S_OK @test(sake_d3d11_core::object::binding::tests::mapping::a_dynamic_buffer_is_mapped) @test(sake::guests d3d10res::the_default_host_matches_windows)
    MapLine10((ComObject, Index, ValueType, Flags, Va)) = |binding: Binding<'_>, (this, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)| mapped(binding, this, (sub.0, kind.0, flags.0), out);
    /// ID3D10Texture2D::Map。
    ///
    /// # 契約
    /// - 拒む: ID3D10Buffer の Map と同じ
    /// - 後: 写せれば番地と行の歩幅を書いて S_OK @test(sake_d3d11_core::object::binding::tests::mapping::a_dynamic_buffer_is_mapped) @test(sake::guests d3d10res::the_default_host_matches_windows)
    MapPlane10((ComObject, Index, ValueType, Flags, Va)) = |binding: Binding<'_>, (this, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)| mapped(binding, this, (sub.0, kind.0, flags.0), out);
    /// ID3D10Texture3D::Map。
    ///
    /// # 契約
    /// - 拒む: ID3D10Buffer の Map と同じ
    /// - 後: 写せれば番地と行と面の歩幅を書いて S_OK @test(sake_d3d11_core::object::binding::tests::mapping::a_dynamic_buffer_is_mapped) @test(sake::guests d3d10lim::the_default_host_matches_windows)
    MapVolume10((ComObject, Index, ValueType, Flags, Va)) = |binding: Binding<'_>, (this, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)| mapped(binding, this, (sub.0, kind.0, flags.0), out);
    /// ID3D10Buffer::Unmap。
    ///
    /// # 契約
    /// - 拒む: 資源でない
    /// - 後: 何も変えない @test(sake_d3d11_core::object::binding::tests::mapping::a_dynamic_buffer_is_mapped) @test(sake::guests d3d10res::the_default_host_matches_windows)
    UnmapBuffer10((ComObject,)) = |binding: Binding<'_>, (this,): (ComObject,)| unmapped(binding, this);
    /// ID3D10Texture1D・2D・3D の Unmap。
    ///
    /// # 契約
    /// - 拒む: 資源でない
    /// - 後: 何も変えない @test(sake_d3d11_core::object::binding::tests::mapping::a_dynamic_buffer_is_mapped) @test(sake::guests d3d10res::the_default_host_matches_windows)
    UnmapTexture10((ComObject, Index)) = |binding: Binding<'_>, (this, _sub): (ComObject, Index)| unmapped(binding, this);
}
