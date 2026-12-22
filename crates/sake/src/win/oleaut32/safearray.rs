//! SAFEARRAY (oleaut32 の `SafeArray*`)。
//!
//! 全て Windows 実機 (guest/samake.golden・guest/sause.golden・guest/saown.golden) で測った。
//! - 記述は CoTaskMemAlloc の一つのブロックで、先頭の [`HIDDEN`] バイトに型 (記述のすぐ前の語) か IID を置き、その後ろに記述の
//!   [`HEAD`] バイトと、範囲 (数と下限) を次元の逆の順に並べる。データは別のブロックで、SafeArrayCreateVector だけは記述と同じ
//!   ブロックの範囲のすぐ後ろ。
//! - 確保か解放をした呼び出しは、成功すれば最後のエラーを 0 にする。他は最後のエラーを変えない。
//! - 錠のかかった配列は、放すのも作り直すのも DISP_E_ARRAYISLOCKED。

pub(in crate::win) mod access;
pub(super) mod bytes;
pub(in crate::win) mod copy;
pub(super) mod elements;
mod layout;
pub(in crate::win) mod make;
pub(in crate::win) mod redim;
pub(in crate::win) mod release;

use crate::end::End;
use crate::guest::Va;
use crate::win::api::unsupported;
use crate::win::cases::Oleaut32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::oleaut32::{Oleaut32, needs};

use super::answer::{DISP_E_ARRAYISLOCKED, DISP_E_BADINDEX, DISP_E_OVERFLOW, E_INVALIDARG, E_OUTOFMEMORY, E_POINTER, E_UNEXPECTED, S_OK, Stop, after, bytes_at, failed, put, settled};

use self::layout::{Bound, Owned};

/// 記述の前の、型か IID の置き場所の大きさ。
const HIDDEN: u32 = 16;
/// 範囲の前までの記述の大きさ。
const HEAD: u32 = 16;
/// 範囲一つの大きさ。
const BOUND: u32 = 8;

/// 番地 `at` の範囲 `count` 個 (置いてある順)。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 数と下限の組 @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地と個数はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Va, u16) -> Result<Vec<Bound>, Stop>)]
fn bounds_at(ctx: &mut Ctx<'_, '_, Oleaut32>, at: Va, count: u16) -> Result<Vec<Bound>, Stop> {
    let bytes = bytes_at(ctx, at, u32::from(count).saturating_mul(BOUND))?;
    Ok(bytes.as_chunks::<8>().0.iter().map(|bytes| Bound::from_bytes(*bytes)).collect())
}

/// 番地 `at` の 32 ビットの添字 `count` 個。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 符号付きの添字 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地と個数はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Va, u16) -> Result<Vec<i32>, Stop>)]
fn indices_at(ctx: &mut Ctx<'_, '_, Oleaut32>, at: Va, count: u16) -> Result<Vec<i32>, Stop> {
    let bytes = bytes_at(ctx, at, u32::from(count).saturating_mul(4))?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|bytes| i32::from_le_bytes(*bytes)).collect())
}

/// ゲストの記述の、範囲の前までの欄。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Array {
    /// 記述の番地。
    at: u32,
    dims: u16,
    /// FADF_* の旗。
    features: u16,
    /// 要素の大きさ。
    element: u32,
    /// 錠の数。
    locks: u32,
    /// データの番地 (無ければ 0)。
    data: u32,
}

impl Array {
    /// 番地 `at` の記述。
    ///
    /// # 契約
    /// - 拒む: NULL なら `null` の答え、触れられなければ access violation の答え、kome の失敗なら `End`
    /// - 後: 記述の欄 @test(sake::guests sause::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
    #[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32, u32) -> Result<Array, Stop>)]
    fn read(ctx: &mut Ctx<'_, '_, Oleaut32>, at: u32, null: u32) -> Result<Array, Stop> {
        if at == 0 {
            return Err(failed(null));
        }
        let [kind, element, locks, data] = ctx.read_or_raise::<[u32; 4]>(Va::new(at))?.map_err(Stop::Answer)?;
        let [first, second, third, fourth] = kind.to_le_bytes();
        Ok(Array { at, dims: u16::from_le_bytes([first, second]), features: u16::from_le_bytes([third, fourth]), element, locks, data })
    }

    /// 旗 `flag` のどれかが立っているか。
    ///
    /// # 契約
    /// - 後: 共に立つビットが在れば真
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(Self, u16) -> bool)]
    const fn has(self, flag: u16) -> bool {
        self.features & flag != 0
    }

    /// 範囲の置き場所。
    ///
    /// # 契約
    /// - 後: 記述の [`HEAD`] バイト後ろ
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> Va)]
    const fn bounds(self) -> Va {
        after(self.at, HEAD)
    }

    /// 旗を `features` にする。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
    /// - 後: 記述の旗を書いた @test(sake::guests sause::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    ///
    /// 篩型で絞らない: 旗はどの値でも (書くだけ)
    #[flux_rs::spec(fn(Self, &mut Ctx<Oleaut32>, u16) -> Result<(), Stop>)]
    fn set_features(self, ctx: &mut Ctx<'_, '_, Oleaut32>, features: u16) -> Result<(), Stop> {
        put(ctx, after(self.at, 2), &features.to_le_bytes())
    }

    /// 錠の数を `locks` にする。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
    /// - 後: 記述の錠の数を書いた @test(sake::guests sause::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    ///
    /// 篩型で絞らない: 数はどの値でも (書くだけ)
    #[flux_rs::spec(fn(Self, &mut Ctx<Oleaut32>, u32) -> Result<(), Stop>)]
    fn set_locks(self, ctx: &mut Ctx<'_, '_, Oleaut32>, locks: u32) -> Result<(), Stop> {
        put(ctx, after(self.at, 8), &locks.to_le_bytes())
    }

    /// データの番地を `data` にする。
    ///
    /// # 契約
    /// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
    /// - 後: 記述のデータの番地を書いた @test(sake::guests sause::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (書くだけ)
    #[flux_rs::spec(fn(Self, &mut Ctx<Oleaut32>, u32) -> Result<(), Stop>)]
    fn set_data(self, ctx: &mut Ctx<'_, '_, Oleaut32>, data: u32) -> Result<(), Stop> {
        put(ctx, after(self.at, 12), &data.to_le_bytes())
    }

    /// 要素の持つ、放すもの。
    ///
    /// # 契約
    /// - 拒む: レコードの配列 (FADF_RECORD) は `api` の `Unsupported`。数の配列なら `None`
    /// - 後: [`layout::owned`] @test(sake::guests saown::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self, &str) -> Result<Option<Owned>, Stop>)]
    fn owned(self, api: &'static str) -> Result<Option<Owned>, Stop> {
        if self.has(layout::RECORD) {
            return Err(unsupported(api, Oleaut32Case::RecordArray).into());
        }
        Ok(layout::owned(self.features))
    }
}

/// 0 で埋めた `size` バイトのブロック。
///
/// # 契約
/// - 拒む: 取れなければ `None` で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY
/// - 後: ブロックの先頭で、最後のエラーは 0 @test(sake::guests samake::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープの領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ヒープが断る)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<Option<u32>, End>)]
fn block(ctx: &mut Ctx<'_, '_, Oleaut32>, size: u32) -> Result<Option<u32>, End> {
    let start = needs::heap_alloc(ctx, size, true)?;
    ctx.set_last_error(if start.is_some() { WinError::SUCCESS } else { WinError::NOT_ENOUGH_MEMORY })?;
    Ok(start)
}

/// ブロック `start` を放す。
///
/// # 契約
/// - 拒む: ヒープのブロックでなければ `api` の `Unsupported`、スレッド環境へ書けなければ `End`
/// - 後: 放して、最後のエラーは 0 @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ヒープが確かめる)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, u32) -> Result<(), End>)]
fn free(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, start: u32) -> Result<(), End> {
    if !needs::heap_free(ctx, start) {
        return Err(unsupported(api, Oleaut32Case::ArrayNotAllocated));
    }
    ctx.set_last_error(WinError::SUCCESS)
}
