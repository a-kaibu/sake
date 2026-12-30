//! シェーダーの定数: 頂点と画素の、浮動小数点・整数・真偽。
//!
//! 実機 (guest/d3d9param.golden): 値は語のまま覚え、読むと同じ語が返る。番号の範囲が一つでも外なら何も変えず、何も書かず
//! D3DERR_INVALIDCALL。

use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_num::host_len;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::set_value;
use crate::common::lives::Cleanup;
use crate::common::reclaim::Reclaiming;
use crate::common::{D3D_OK, INVALIDCALL};
use crate::d3d9::calling::{Calling, device, refused, write_words};
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::sizes::{Registers, Span, dword_bytes};
use crate::d3d9::state::Key;

/// 定数の一つの並び。
pub trait Bank {
    /// 番号の定数の状態。
    fn key(index: u32) -> Key;
    /// 定数の数と、一つの定数の語の数。
    const REGISTERS: Registers;
}

macro_rules! bank {
    ($(#[$meta:meta])* $name:ident, $key:ident, $count:literal, $width:literal) => {
        $(#[$meta])*
        pub struct $name;

        impl Bank for $name {
            fn key(index: u32) -> Key {
                Key::$key(index)
            }

            const REGISTERS: Registers = Registers { count: $count, width: $width };
        }
    };
}

bank!(
    /// 頂点シェーダーの浮動小数点の定数。
    VertexFloats, VertexFloat, 256, 4
);
bank!(
    /// 頂点シェーダーの整数の定数。
    VertexInts, VertexInt, 16, 4
);
bank!(
    /// 頂点シェーダーの真偽の定数。
    VertexBools, VertexBool, 16, 1
);
bank!(
    /// 画素シェーダーの浮動小数点の定数。
    PixelFloats, PixelFloat, 224, 4
);
bank!(
    /// 画素シェーダーの整数の定数。
    PixelInts, PixelInt, 16, 4
);
bank!(
    /// 画素シェーダーの真偽の定数。
    PixelBools, PixelBool, 16, 1
);

/// 並び `B` の `first` 番からの `count` 個を `from` の語にする、SetVertexShaderConstant* と SetPixelShaderConstant* の答えと返すもの。
pub struct SetConstants<B>(PhantomData<B>);

impl<B: Bank> Reclaiming for SetConstants<B> {
    type Args = (ComObject, Index, Va, DataLength);
    type State<'a> = Calling<'a>;

    /// 定数を据える。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読めない引数なら止まる
    /// - 後: 範囲の定数は渡した語で D3D_OK。並びの外へ出る範囲は何も変えず INVALIDCALL @test(super::tests::constants_come_back)
    /// - 失敗: 変えうる objects — 値を置いた後で止まる
    fn run(state: Calling<'_>, (this, first, from, count): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let Calling { objects, mut guest } = state;
        device(objects, this.0)?;
        let Some(end) = B::REGISTERS.end(Span { first: first.0, count: count.0 }) else {
            return Ok((INVALIDCALL, Cleanup::default()));
        };
        let bytes = guest.read_vec(from, host_len(dword_bytes(B::REGISTERS.words(count.0)))).map_err(|_| refused(D3d9Case::UnreadableArgs))?;
        let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
        let mut cleanup = Cleanup::default();
        for (index, value) in (first.0..end).zip(words.chunks_exact(host_len(B::REGISTERS.width))) {
            cleanup.append(set_value(objects, this.0, B::key(index), value.into())?);
        }
        Ok((D3D_OK, cleanup))
    }
}

/// 並び `B` の `first` 番からの `count` 個の語を `out` へ書く。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら止まる
/// - 後: 範囲の定数の語 (設定していなければ 0) を書いて D3D_OK。並びの外へ出る範囲は何も書かず INVALIDCALL @test(super::tests::constants_come_back)
pub fn get_constants<B: Bank>(state: Calling<'_>, (this, first, out, count): (ComObject, Index, Va, DataLength)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let now = &device(objects, this.0)?.state;
    let Some(end) = B::REGISTERS.end(Span { first: first.0, count: count.0 }) else {
        return Ok(Answer::new(INVALIDCALL));
    };
    let mut words = Vec::with_capacity(host_len(B::REGISTERS.words(count.0)));
    for index in first.0..end {
        words.extend_from_slice(now.value(B::key(index)).ok_or(Halt::Broken(Broken::State("初めの値の無い定数の番号")))?);
    }
    write_words(&mut guest, out, &words)?;
    Ok(Answer::new(D3D_OK))
}
