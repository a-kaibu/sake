//! SAFEARRAY (oleaut32 の `SafeArray*`)。
//!
//! 全て Windows 実機 (guest/samake.golden・guest/sause.golden) で測った。
//! - 記述は CoTaskMemAlloc の一つのブロックで、先頭の [`HIDDEN`] バイトに型 (記述のすぐ前の語) か IID を置き、その後ろに記述の
//!   [`HEAD`] バイトと、範囲 (数と下限) を次元の逆の順に並べる。データは別のブロックで、SafeArrayCreateVector だけは記述と同じ
//!   ブロックの範囲のすぐ後ろ。
//! - 確保か解放をした呼び出しは、成功すれば最後のエラーを 0 にする。他は最後のエラーを変えない。
//! - 錠のかかった配列は、放すのも作り直すのも DISP_E_ARRAYISLOCKED。

pub(in crate::win) mod access;
mod layout;
pub(in crate::win) mod make;
pub(in crate::win) mod redim;
pub(in crate::win) mod release;

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::Oleaut32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::oleaut32::{Oleaut32, needs};

use self::layout::Bound;

/// 記述の前の、型か IID の置き場所の大きさ。
const HIDDEN: u32 = 16;
/// 範囲の前までの記述の大きさ。
const HEAD: u32 = 16;
/// 範囲一つの大きさ。
const BOUND: u32 = 8;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// E_UNEXPECTED (錠の数の端)。
const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// DISP_E_OVERFLOW。
const DISP_E_OVERFLOW: u32 = 0x8002_000A;
/// DISP_E_BADINDEX。
const DISP_E_BADINDEX: u32 = 0x8002_000B;
/// DISP_E_ARRAYISLOCKED。
const DISP_E_ARRAYISLOCKED: u32 = 0x8002_000D;

/// 処理の途中で決まった終わり方。
enum Stop {
    /// ゲストへの答え (失敗の HRESULT か access violation)。
    Answer(Reply),
    /// 実行の終わり。
    End(End),
}

impl From<End> for Stop {
    fn from(end: End) -> Self {
        Stop::End(end)
    }
}

/// 失敗の HRESULT `code` で終わる。
///
/// # 契約
/// - 後: `code` を返す答え
///
/// 篩型で絞らない: 値はどの値でも (返すだけ)
#[flux_rs::spec(fn(u32) -> Stop)]
const fn failed(code: u32) -> Stop {
    Stop::Answer(Reply::Return(code))
}

/// 処理の答え `done` を API の答えにする。
///
/// # 契約
/// - 拒む: 実行の終わりなら `End`
/// - 後: 値か、途中で決まった答え
///
/// 篩型で絞らない: 値はどの値でも (返すだけ)
#[flux_rs::spec(fn(Result<u32, Stop>) -> Result<Reply, End>)]
fn settled(done: Result<u32, Stop>) -> Result<Reply, End> {
    match done {
        Ok(value) => Ok(Reply::Return(value)),
        Err(Stop::Answer(reply)) => Ok(reply),
        Err(Stop::End(end)) => Err(end),
    }
}

/// 番地 `start` から `offset` バイト後ろ。
///
/// # 契約
/// - 後: 32 ビットで回る和
///
/// 篩型で絞らない: 番地はどの値でも (ゲストの足し算と同じに回る)
#[flux_rs::spec(fn(u32, u32) -> Va)]
const fn after(start: u32, offset: u32) -> Va {
    Va::new(start.wrapping_add(offset))
}

/// `at` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書いた @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地とバイト列はどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Va, &[u8]) -> Result<(), Stop>)]
fn put(ctx: &mut Ctx<'_, '_, Oleaut32>, at: Va, bytes: &[u8]) -> Result<(), Stop> {
    ctx.write_or_raise(at, bytes)?.map_err(Stop::Answer)
}

/// `at` の `len` バイト。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 読んだバイト @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地と長さはどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Va, u32) -> Result<Vec<u8>, Stop>)]
fn bytes_at(ctx: &mut Ctx<'_, '_, Oleaut32>, at: Va, len: u32) -> Result<Vec<u8>, Stop> {
    let call = ctx.at();
    abi::read_vec(ctx.process(), ctx.env(), at, host_len(len)).or_raise(call)?.map_err(Stop::Answer)
}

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
struct Array {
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

    /// データの `from` バイト目から `to` バイト目の前までに、放すものを持つ要素が無いことを確かめる。
    ///
    /// # 契約
    /// - 拒む: 放すもののある型の配列に、0 でないバイトがあれば `api` の `Unsupported`。触れられなければ access violation の答え、kome の失敗なら `End`
    /// - 後: 数の配列か、全ての要素が空 @test(sake::guests samake::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも (ゲストのメモリを読むだけ)
    #[flux_rs::spec(fn(Self, &mut Ctx<Oleaut32>, &str, u32, u32) -> Result<(), Stop>)]
    fn check_empty(self, ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, from: u32, to: u32) -> Result<(), Stop> {
        if self.has(layout::OWNING) && from < to && bytes_at(ctx, after(self.data, from), to.saturating_sub(from))?.iter().any(|byte| *byte != 0) {
            return Err(unsupported(api, Oleaut32Case::OwningElements).into());
        }
        Ok(())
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
