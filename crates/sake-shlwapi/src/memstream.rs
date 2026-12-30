//! メモリの上の流れ (shlwapi の `SHCreateMemStream` と、その IStream) の表と、流れの関数の頼みの運び方。
//!
//! Windows 実機 (808) で測った決まり (guest/memstream.golden):
//! - 位置と長さは 32 ビットで、Seek・SetSize の上の 32 ビットは見ない (CopyTo の数だけは 64 ビット)。Seek の移動は符号付きで、0 から 0x7FFFFFFF の外へは
//!   STG_E_INVALIDFUNCTION、知らない起点は STG_E_INVALIDPARAMETER で、どちらも動かさず何も書かない。長さを越えてもよい。
//! - Read は、読む数が 0 でなく中身の残りが無いときだけ S_FALSE。Write は長さとの間を 0 で埋めて伸ばす (数が 0 なら伸ばさない)。
//! - SetSize は位置を変えず、伸ばした所は 0。Commit は S_OK、Revert・LockRegion・UnlockRegion は E_NOTIMPL。
//! - Clone は中身を分け合い、位置だけを写す。
//! - 最後のエラーは、combase がまだ読み込まれていないときの SHCreateMemStream だけが、combase を読み込んで 2 にし、他は変えない。
//!
//! 中身はプロセスのヒープのブロックに置く。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::state;
use sake_save::Save;
use sake_shlwapi_core::memstream::calls::{add_ref, commit, lock_region, query_interface, read, revert, seek, stat, unlock_region};
use sake_shlwapi_core::memstream::life::{Create, Release, Twin};
use sake_shlwapi_core::memstream::resize::{CopyTo, Resized, SetSize, Write};
use sake_shlwapi_core::memstream::want::{Got, Want};

use super::{Shlwapi, needs};

/// メモリの上の流れを作る関数。
pub static APIS: [Api; 1] = [
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "SHCreateMemStream", step(needs::streams) Create) },
];

/// SHCreateMemStream の流れの IStream (objidl.h の宣言の順)。
pub static MEMORY_STREAM: Interface = Interface {
    module: sake::win::api::Dll::Shlwapi,
    name: "IStream",
    slots: &[
        Slot::Api(api!(Shlwapi, "IStream::QueryInterface", narrow pure(needs::streams) query_interface)),
        Slot::Api(api!(Shlwapi, "IStream::AddRef", narrow pure(needs::streams) add_ref)),
        Slot::Api(api!(Shlwapi, "IStream::Release", narrow step(needs::streams) Release)),
        Slot::Api(api!(Shlwapi, "IStream::Read", narrow pure(needs::streams) read)),
        Slot::Api(api!(Shlwapi, "IStream::Write", narrow step(needs::streams) Resized<Write>)),
        Slot::Api(api!(Shlwapi, "IStream::Seek", narrow pure(needs::streams) seek)),
        Slot::Api(api!(Shlwapi, "IStream::SetSize", narrow step(needs::streams) Resized<SetSize>)),
        Slot::Api(api!(Shlwapi, "IStream::CopyTo", narrow step(needs::streams) Resized<CopyTo>)),
        Slot::Api(api!(Shlwapi, "IStream::Commit", narrow pure(needs::streams) commit)),
        Slot::Api(api!(Shlwapi, "IStream::Revert", narrow pure(needs::streams) revert)),
        Slot::Api(api!(Shlwapi, "IStream::LockRegion", narrow pure(needs::streams) lock_region)),
        Slot::Api(api!(Shlwapi, "IStream::UnlockRegion", narrow pure(needs::streams) unlock_region)),
        Slot::Api(api!(Shlwapi, "IStream::Stat", narrow pure(needs::streams) stat)),
        Slot::Api(api!(Shlwapi, "IStream::Clone", narrow step(needs::streams) Twin)),
    ],
};

/// この DLL のインターフェイスの全て。保存は名前で書くので、ここから引けないものはゲストに渡せない。
pub static INTERFACES: [&Interface; 1] = [
    &MEMORY_STREAM,
];

impl Carry<Shlwapi> for Want {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shlwapi>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        let got = match self {
            Self::Heap(wanted) => Got::Address(super::heap::served(ctx, wanted)?),
            Self::Open => Got::Address(Some(ctx.com_object(&MEMORY_STREAM)?)),
            Self::Close(addr) => {
                ctx.free_com_object(addr)?;
                Got::Address(Some(addr))
            }
            Self::LoadStreams => Got::Loaded(needs::load_streams(ctx, "SHCreateMemStream")?),
        };
        Ok(Carried::Now(got, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Got, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}
