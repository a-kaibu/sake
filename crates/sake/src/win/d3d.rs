//! Direct3D 8 と 9 に共通の、HRESULT と、検査の答えと、アダプターの識別の並べ方。
//!
//! どちらの DLL も CI の Windows の同じ描画装置 (Microsoft Basic Render Driver) で測った。答えの表は DLL ごとに持つ。UpdateTexture が写す所の記録も同じ。

pub(in crate::win) mod beam;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::cases::Case;
use crate::win::ctx::{Ctx, DllState};

/// S_OK。
pub(in crate::win) const D3D_OK: u32 = 0;
/// D3DERR_INVALIDCALL。
pub(in crate::win) const INVALIDCALL: u32 = 0x8876_086C;
/// D3DERR_INVALIDDEVICE。
pub(in crate::win) const INVALIDDEVICE: u32 = 0x8876_086B;
/// D3DERR_NOTAVAILABLE。
pub(in crate::win) const NOTAVAILABLE: u32 = 0x8876_086A;
/// D3DERR_NOTFOUND。
pub(in crate::win) const NOTFOUND: u32 = 0x8876_0866;
/// D3DERR_MOREDATA。
pub(in crate::win) const MOREDATA: u32 = 0x8876_0867;
/// E_NOINTERFACE。
pub(in crate::win) const NOINTERFACE: u32 = 0x8000_4002;
/// E_OUTOFMEMORY。
pub(in crate::win) const OUTOFMEMORY: u32 = 0x8007_000E;
/// 私有のデータの大きさの限り。ゲストのメモリを読む前に確かめる。
pub(in crate::win) const PRIVATE_LIMIT: u32 = 0x0100_0000;
/// GUID の四語。
pub(in crate::win) type Guid = [u32; 4];
/// IUnknown の番号。
pub(in crate::win) const IID_UNKNOWN: Guid = [0x0000_0000, 0x0000_0000, 0x0000_00C0, 0x4600_0000];
/// D3DOK_NOAUTOGEN。
const NOAUTOGEN: u32 = 0x0876_086F;

/// 1.0 のビット。
const ONE: u32 = 0x3F80_0000;
/// 単位行列 (D3DMATRIX)。
pub(in crate::win) const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];
/// D3DLIGHT8 の語の数。
pub(in crate::win) const LIGHT: usize = 26;
/// 点けた印。
pub(in crate::win) const LIGHT_ON: u32 = 0x80;
/// 据えずに点けた光: 白い平行光 (D3DLIGHT_DIRECTIONAL) で、向きは +z。
pub(in crate::win) const DEFAULT_LIGHT: [u32; LIGHT] = [3, ONE, ONE, ONE, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, ONE, 0, 0, 0, 0, 0, 0, 0];

/// 変換の番号 (D3DTRANSFORMSTATETYPE) か。
///
/// # 契約
/// - 後: 実機が受けた番号なら真 @test(sake::guests d3d8state::the_default_host_matches_windows) @kani(d3d8_transforms)
///
/// 篩型で絞らない: 引数はどの値でも (全ての語で定まる)
pub(in crate::win) const fn is_transform(state: u32) -> bool {
    matches!(state, 2 | 3 | 16..=23 | 256..=511)
}

/// 私有のデータを書く前の答え。`data` は出力先、`room` は渡された大きさ、`len` は要る大きさ。
///
/// # 契約
/// - 拒む: データを書くなら `None`
/// - 後: 出力先が NULL なら D3D_OK、足りない大きさなら D3DERR_MOREDATA @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d9own::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地と大きさはどの値でも (比べるだけ)
const fn early_answer(data: u32, room: u32, len: u32) -> Option<u32> {
    if data == 0 {
        Some(D3D_OK)
    } else if room < len {
        Some(MOREDATA)
    } else {
        None
    }
}

/// 私有のデータの要る大きさ `len` を `size` へ書き、データを書く前に答えが決まればその答え。
///
/// # 契約
/// - 拒む: 渡された大きさを読めないか、要る大きさを書けなければ、`cases` の読めない場合か書けない場合の `End`
/// - 後: `size` の語は `len`。答えは [`early_answer`] @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d9own::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地と大きさはどの値でも (ゲストのメモリを読み書きして比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<D>, &str, (C, C), (Va, Va), u32) -> Result<Option<Reply>, End>)]
pub(in crate::win) fn sized_answer<D: DllState, C: Into<Case>>(ctx: &mut Ctx<'_, '_, D>, api: &'static str, (unreadable, unwritable): (C, C), (data, size): (Va, Va), len: u32) -> Result<Option<Reply>, End> {
    let room = abi::read_value::<u32>(ctx.process(), ctx.env(), size).or_unsupported(api, unreadable)?;
    abi::write_bytes(ctx.process(), ctx.env(), size, &len.to_le_bytes()).or_unsupported(api, unwritable)?;
    Ok(early_answer(data.get(), room, len).map(Reply::Return))
}

/// 検査の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Answer {
    /// D3D_OK。
    Ok,
    /// D3DERR_NOTAVAILABLE。
    NotAvailable,
    /// D3DOK_NOAUTOGEN。
    NoAutogen,
    /// D3DERR_INVALIDCALL。
    InvalidCall,
    /// D3DERR_INVALIDDEVICE。
    InvalidDevice,
}

impl Answer {
    /// 答えの番号。
    ///
    /// # 契約
    /// - 後: 名前の HRESULT @test(sake::guests d3d9caps::the_default_host_matches_windows) @test(sake::guests d3d8caps::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (決まった番号を返すだけ)
    pub(in crate::win) const fn code(self) -> u32 {
        match self {
            Answer::Ok => D3D_OK,
            Answer::NotAvailable => NOTAVAILABLE,
            Answer::NoAutogen => NOAUTOGEN,
            Answer::InvalidCall => INVALIDCALL,
            Answer::InvalidDevice => INVALIDDEVICE,
        }
    }
}

/// DriverVersion の下位の語。d3d10warp.dll の版の終わりの二つの番号 (実機の CI の 26100.33648) で、Windows の更新のたびに変わるので
/// golden には無い。
const DRIVER_BUILD: u32 = 0x65F4_8370;

/// 旗ごとの D3DADAPTER_IDENTIFIER8・9 の、書く文字列と語。
#[derive(Debug)]
pub(in crate::win) struct Identifier<const TEXTS: usize> {
    /// 旗。
    pub(in crate::win) flags: u32,
    /// 512 バイトずつの場所に置く文字列 (Driver・Description・9 だけの DeviceName)。
    pub(in crate::win) texts: [&'static str; TEXTS],
    /// DriverVersion の上位の語から後ろの語。
    pub(in crate::win) words: [u32; 10],
}

impl<const TEXTS: usize> Identifier<TEXTS> {
    /// 構造体の全てのバイト。文字列の後ろは 0、終わりの 44 バイトが DriverVersion から後ろ。
    ///
    /// # 契約
    /// - 拒む: 文字列か語が `BYTES` に収まらなければ `None`
    /// - 後: 512 バイトごとの文字列と、終わりに詰めた DriverVersion から後ろの語 @test(sake::guests d3d9caps::the_default_host_matches_windows) @test(sake::guests d3d8caps::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない (表の行を並べるだけ)
    pub(in crate::win) fn bytes<const BYTES: usize>(&self) -> Option<[u8; BYTES]> {
        let mut bytes = [0; BYTES];
        for (field, text) in bytes.chunks_mut(512).zip(&self.texts) {
            field.get_mut(..text.len())?.copy_from_slice(text.as_bytes());
        }
        let (_, tail) = bytes.split_last_chunk_mut::<44>()?;
        for (slot, word) in tail.as_chunks_mut::<4>().0.iter_mut().zip(std::iter::once(&DRIVER_BUILD).chain(&self.words)) {
            slot.copy_from_slice(&word.to_le_bytes());
        }
        Some(bytes)
    }
}

/// 表 `known` の、旗 `flags` の識別の全てのバイト。
///
/// # 契約
/// - 拒む: 受けない旗か、`BYTES` に収まらない行なら `None`
/// - 後: [`Identifier::bytes`] @test(sake::guests d3d9caps::the_default_host_matches_windows) @test(sake::guests d3d8caps::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (表を引くだけ)
pub(in crate::win) fn identified<const TEXTS: usize, const BYTES: usize>(known: &[Identifier<TEXTS>], flags: u32) -> Option<[u8; BYTES]> {
    known.iter().find(|identifier| identifier.flags == flags)?.bytes()
}

/// 別々に覚える矩形の数の限り。
const PARTS: usize = 6;

/// SYSTEMMEM のテクスチャの、書き換えた所。`P` は矩形か、立体の範囲。
///
/// 実機: 作ったばかりのテクスチャは全体が書き換えた所。書くための Lock はその矩形を、AddDirtyRect は渡した矩形を足す。矩形は
/// 六つまで別々に覚え、七つ目からは全体を書き換えた所にする。UpdateTexture は書き換えた所だけを写して記録を空にする。
#[derive(Clone, Debug)]
pub(in crate::win) struct Dirty<P> {
    /// 足した範囲。
    parts: Vec<P>,
}

impl<P> Dirty<P> {
    /// 矩形 `part` だけを書き換えた記録。
    ///
    /// # 契約
    /// - 後: `part` だけを持つ記録 @test(added_rectangles_cover_their_union_until_there_are_too_many)
    ///
    /// 篩型で絞らない: 矩形はどの値でも (覚えるだけ)
    pub(in crate::win) fn all(part: P) -> Self {
        Dirty { parts: vec![part] }
    }

    /// 大きさ `bounds` の面の矩形 `part` を足す。
    ///
    /// # 契約
    /// - 前: `part` は空でなく `bounds` の中 @caller
    /// - 後: 足した矩形が [`PARTS`] までなら、記録の表す画素は前の画素と `part` の画素。越えれば `bounds` の全て @test(added_rectangles_cover_their_union_until_there_are_too_many)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 座標はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, P, P))]
    pub(in crate::win) fn add(&mut self, bounds: P, part: P) {
        if self.parts.len() < PARTS {
            self.parts.push(part);
        } else {
            self.parts.clear();
            self.parts.push(bounds);
        }
    }

    /// 書き換えた所を取り出して、記録を空にする。
    ///
    /// # 契約
    /// - 後: 足した順の矩形。記録に書き換えた所は無い @test(added_rectangles_cover_their_union_until_there_are_too_many)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 座標はどの値でも (返すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Vec<P>)]
    pub(in crate::win) fn take(&mut self) -> Vec<P> {
        std::mem::take(&mut self.parts)
    }
}

#[cfg(test)]
mod tests {
    use super::{Dirty, PARTS};
    use crate::win::geom::Rect;

    /// 六つまでは足した矩形の画素の和、七つ目からは全体。
    #[test]
    fn added_rectangles_cover_their_union_until_there_are_too_many() {
        const SIDE: u32 = 8;
        let bounds = Rect { left: 0, top: 0, right: SIDE, bottom: SIDE };
        let given = [(0, 0, 2, 2), (1, 1, 4, 3), (0, 0, 2, 2), (5, 0, 6, 8), (7, 7, 8, 8), (0, 6, 3, 7), (2, 2, 3, 3), (4, 4, 5, 5)].map(|(left, top, right, bottom)| Rect { left, top, right, bottom });
        let mut dirty = Dirty::all(given[0]);
        for index in 0..given.len() - 1 {
            dirty.add(bounds, given[index + 1]);
            let parts = dirty.clone().take();
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let union = given.iter().take(index + 2).any(|part| part.contains(x, y));
                    assert_eq!(parts.iter().any(|part| part.contains(x, y)), union || index + 1 >= PARTS, "{index} ({x},{y})");
                }
            }
        }
        assert!(!dirty.take().is_empty() && dirty.take().is_empty());
    }
}
