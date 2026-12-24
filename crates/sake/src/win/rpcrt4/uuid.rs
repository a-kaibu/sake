//! rpcrt4 の UUID (`Uuid*`) と、その文字列 (`RpcStringFree*`)。
//!
//! 全て Windows 実機 (guest/uuid.golden・guest/uuidfirst.golden と、guest/uuidstart.h の五つのゲスト) で測った。
//! - 文字列は波括弧の無い小文字の `8-4-4-4-12` で、プロセスのヒープの丁度の大きさのブロックに置く。読むときは大文字も良く、前後に
//!   一字でも余れば RPC_S_INVALID_STRING_UUID で何も書かない。NULL の文字列は 0 の UUID。
//! - UuidEqual と UuidIsNil は、NULL を 0 の UUID とみなし、状態に RPC_S_OK を書く。
//! - rpcrt4 は、UuidToString・NULL でない文字列の UuidFromStringA・UuidCreateSequential が初めて呼ばれたときに自分を初期化し、最後の
//!   エラーを ERROR_ACCESS_DENIED にする。他の関数 (UuidFromStringW と UuidCreate も) は初期化せず、最後のエラーは他のどの呼び出しでも
//!   変わらない。
//! - UuidCreate は版 4 (乱数)、UuidCreateSequential は版 1 (時刻と網の番地)。続けて呼んだ UuidCreateSequential は時刻だけが一つ
//!   (100 ナノ秒) 増える。sake の仮想の機械は網の番地を持たないので、Windows の網の装置の無い機械と同じに、乱数の番地 (RFC 4122 の
//!   組の印を立てる) を使い、答えは RPC_S_UUID_LOCAL_ONLY。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Rpcrt4Case;
use crate::win::ctx::Ctx;
use crate::win::encoding::Encoding;
use crate::win::error::WinError;
use crate::win::rpcrt4::{Rpcrt4, needs};

#[cfg(kani)]
mod proofs;

/// UUID と文字列の関数。
pub static APIS: [Api; 11] = [
    api!(Rpcrt4, "RpcStringFreeA", typed rpc_string_free),
    api!(Rpcrt4, "RpcStringFreeW", typed rpc_string_free),
    api!(Rpcrt4, "UuidCreate", typed uuid_create),
    api!(Rpcrt4, "UuidCreateNil", typed uuid_create_nil),
    api!(Rpcrt4, "UuidCreateSequential", typed uuid_create_sequential),
    api!(Rpcrt4, "UuidEqual", typed uuid_equal),
    api!(Rpcrt4, "UuidFromStringA", typed uuid_from_string_a),
    api!(Rpcrt4, "UuidFromStringW", typed uuid_from_string_w),
    api!(Rpcrt4, "UuidIsNil", typed uuid_is_nil),
    api!(Rpcrt4, "UuidToStringA", typed uuid_to_string_a),
    api!(Rpcrt4, "UuidToStringW", typed uuid_to_string_w),
];

/// RPC_S_OK。
const RPC_S_OK: u32 = 0;
/// RPC_S_INVALID_STRING_UUID。
const RPC_S_INVALID_STRING_UUID: u32 = 1705;
/// RPC_S_UUID_LOCAL_ONLY。
const RPC_S_UUID_LOCAL_ONLY: u32 = 1824;

/// UUID の 16 バイト (メモリの並び)。
type Uuid = [u8; 16];
/// 0 の UUID。
const NIL: Uuid = [0; 16];

/// 文字列と終わりの 0 の、A のバイト数 (W は倍)。
const TEXT_SIZE: u32 = 37;
const _: () = assert!(needs::PLAIN_LEN + 1 == 37);

/// 1582-10-15 (版 1 の時刻の起点) から 1601-01-01 (FILETIME の起点) までの、100 ナノ秒の数。
const GREGORIAN: u64 = 6653 * 24 * 60 * 60 * 10_000_000;
/// 一度に取り置く時刻の数。
const TICKS: u64 = 1000;

/// UuidCreateSequential のために取り置いた時刻。Windows と同じに、時計を見るごとにまとめて取り、一つずつ渡す。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ticks {
    /// 次に渡す時刻。
    next: u64,
    /// 取り置いた時刻の終わり (これは渡さない)。
    end: u64,
}

impl Ticks {
    /// 今が `now` (FILETIME) のときに渡す版 1 の時刻。
    ///
    /// # 契約
    /// - 後: 前に渡したどの時刻よりも後の時刻。取り置きが残っていれば前の次、無ければ `now` から取り直す @kani(rpc_ticks_only_grow)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻はどの値でも (64 ビットで回る)
    #[flux_rs::spec(fn(&mut Self, u64) -> u64)]
    fn take(&mut self, now: u64) -> u64 {
        if self.next == self.end {
            self.next = now.wrapping_add(GREGORIAN).max(self.end);
            self.end = self.next.wrapping_add(TICKS);
        }
        let tick = self.next;
        self.next = tick.wrapping_add(1);
        tick
    }
}

/// 時刻 `ticks` の版 1 の UUID。`node` は時計の列と番地の元の UUID。
///
/// # 契約
/// - 後: 時刻の 60 ビットと版 1、`node` の後ろの 8 バイト (変種はそのまま) に番地の組の印を立てたもの @kani(rpc_sequential_uuid) @test(sake::guests uuid::the_default_host_matches_windows)
///
/// 篩型で絞らない: 時刻とバイトはどの値でも (写すだけ)
const fn sequential(ticks: u64, node: Uuid) -> Uuid {
    let [t0, t1, t2, t3, t4, t5, t6, t7] = ticks.to_le_bytes();
    let [.., s0, s1, n0, n1, n2, n3, n4, n5] = node;
    [t0, t1, t2, t3, t4, t5, t6, (t7 & 0x0F) | 0x10, s0, s1, n0 | 1, n1, n2, n3, n4, n5]
}

/// rpcrt4 が自分を初期化していなければ初期化する。
///
/// # 契約
/// - 拒む: スレッド環境へ書けなければ `End`
/// - 後: プロセスで最初の呼び出しなら最後のエラーを ERROR_ACCESS_DENIED にする @test(sake::guests uuidfirst::the_default_host_matches_windows) @test(sake::guests uuidunits::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 初期化したと覚えた後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>) -> Result<(), End>)]
fn start(ctx: &mut Ctx<'_, '_, Rpcrt4>) -> Result<(), End> {
    if core::mem::replace(&mut ctx.dll_mut().started, true) {
        return Ok(());
    }
    ctx.set_last_error(WinError::ACCESS_DENIED)
}

/// 番地 `out` へ `bytes` を書いて `answer` を返す。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書いて `answer` @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, u32, &[u8], u32) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Rpcrt4>, out: u32, bytes: &[u8], answer: u32) -> Result<Reply, End> {
    Ok(ctx.write_or_raise(Va::new(out), bytes)?.err().unwrap_or(Reply::Return(answer)))
}

/// 番地 `at` の UUID。NULL は 0 の UUID。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 16 バイト @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, u32) -> Result<Result<Uuid, Reply>, End>)]
fn uuid_at(ctx: &mut Ctx<'_, '_, Rpcrt4>, at: u32) -> Result<Result<Uuid, Reply>, End> {
    if at == 0 { Ok(Ok(NIL)) } else { ctx.read_or_raise::<Uuid>(Va::new(at)) }
}

/// 番地 `at` の UUID の文字列を置いた、文字種が `encoding` のブロックの番地を `out` へ書く。
///
/// # 契約
/// - 拒む: NULL の UUID、取れないブロックは `api` の `Unsupported`、触れられない番地は access violation の答え、kome の失敗なら `End`
/// - 後: RpcStringFree で返せる丁度の大きさのブロックに文字列と終わりの 0 を書いて RPC_S_OK。初期化する @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書けずに止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, &str, u32, u32, Encoding) -> Result<Reply, End>)]
fn to_string(ctx: &mut Ctx<'_, '_, Rpcrt4>, api: &'static str, at: u32, out: u32, encoding: Encoding) -> Result<Reply, End> {
    if at == 0 {
        return Err(unsupported(api, Rpcrt4Case::NullUuid));
    }
    let id = match uuid_at(ctx, at)? {
        Ok(id) => id,
        Err(raised) => return Ok(raised),
    };
    start(ctx)?;
    let text = needs::plain_text(&id);
    let wide = encoding == Encoding::Wide;
    let bytes: Vec<u8> = if wide { text.iter().flat_map(|unit| [*unit, 0]).collect() } else { text.to_vec() };
    let block = needs::heap_alloc(ctx, TEXT_SIZE << u32::from(wide))?.ok_or(unsupported(api, Rpcrt4Case::HeapExhausted))?;
    if let Err(raised) = ctx.write_or_raise(Va::new(block), &bytes)? {
        return Ok(raised);
    }
    answer(ctx, out, &block.to_le_bytes(), RPC_S_OK)
}

/// 読んだ文字列 `text` (`None` は長すぎるか文字にならない) の UUID を `out` へ書く。
///
/// # 契約
/// - 拒む: UUID の文字列でなければ何も書かず RPC_S_INVALID_STRING_UUID、書けなければ access violation の答え、kome の失敗なら `End`
/// - 後: 16 バイトを書いて RPC_S_OK @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, Option<&[u16]>, u32) -> Result<Reply, End>)]
fn from_units(ctx: &mut Ctx<'_, '_, Rpcrt4>, text: Option<&[u16]>, out: u32) -> Result<Reply, End> {
    match text.and_then(needs::plain_id) {
        Some(id) => answer(ctx, out, &id, RPC_S_OK),
        None => Ok(Reply::Return(RPC_S_INVALID_STRING_UUID)),
    }
}

/// `UuidToStringA(UUID, 文字列の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`to_string`] @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va, Va)) -> Result<Reply, End>)]
fn uuid_to_string_a(ctx: &mut Ctx<'_, '_, Rpcrt4>, (id, out): (Va, Va)) -> Result<Reply, End> {
    to_string(ctx, "UuidToStringA", id.get(), out.get(), Encoding::Ansi)
}

/// `UuidToStringW(UUID, 文字列の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`to_string`] @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va, Va)) -> Result<Reply, End>)]
fn uuid_to_string_w(ctx: &mut Ctx<'_, '_, Rpcrt4>, (id, out): (Va, Va)) -> Result<Reply, End> {
    to_string(ctx, "UuidToStringW", id.get(), out.get(), Encoding::Wide)
}

/// `UuidFromStringA(文字列, UUID の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL は 0 の UUID。他は初期化して [`from_units`] @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va, Va)) -> Result<Reply, End>)]
fn uuid_from_string_a(ctx: &mut Ctx<'_, '_, Rpcrt4>, (text, out): (Va, Va)) -> Result<Reply, End> {
    if text.get() == 0 {
        return answer(ctx, out.get(), &NIL, RPC_S_OK);
    }
    start(ctx)?;
    let at = ctx.at();
    match abi::read_c_string(ctx.process(), ctx.env(), text, needs::PLAIN_LEN + 1).or_raise(at)? {
        Ok(bytes) => {
            let units = bytes.and_then(|bytes| needs::widened(ctx, &bytes));
            from_units(ctx, units.as_deref(), out.get())
        }
        Err(raised) => Ok(raised),
    }
}

/// `UuidFromStringW(文字列, UUID の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: NULL は 0 の UUID。他は [`from_units`] @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va, Va)) -> Result<Reply, End>)]
fn uuid_from_string_w(ctx: &mut Ctx<'_, '_, Rpcrt4>, (text, out): (Va, Va)) -> Result<Reply, End> {
    if text.get() == 0 {
        return answer(ctx, out.get(), &NIL, RPC_S_OK);
    }
    let at = ctx.at();
    match abi::read_wide(ctx.process(), ctx.env(), text, needs::PLAIN_LEN + 1).or_raise(at)? {
        Ok(units) => from_units(ctx, units.as_ref().map(crate::text::Wide::units), out.get()),
        Err(raised) => Ok(raised),
    }
}

/// `RpcStringFreeA(文字列の変数)` と `RpcStringFreeW(文字列の変数)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 変数の NULL でない文字列を放し、変数を NULL にして RPC_S_OK @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを放した後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va,)) -> Result<Reply, End>)]
fn rpc_string_free(ctx: &mut Ctx<'_, '_, Rpcrt4>, (slot,): (Va,)) -> Result<Reply, End> {
    let text = match ctx.read_or_raise::<u32>(slot)? {
        Ok(text) => text,
        Err(raised) => return Ok(raised),
    };
    if text != 0 && !needs::heap_free(ctx, text) {
        return Err(unsupported("RpcStringFree", Rpcrt4Case::TextNotAllocated));
    }
    answer(ctx, slot.get(), &[0; 4], RPC_S_OK)
}

/// `UuidCreate(UUID の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 呼ぶごとに違う版 4 の UUID を書いて RPC_S_OK @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va,)) -> Result<Reply, End>)]
fn uuid_create(ctx: &mut Ctx<'_, '_, Rpcrt4>, (out,): (Va,)) -> Result<Reply, End> {
    let id = needs::next_guid(ctx);
    answer(ctx, out.get(), &id, RPC_S_OK)
}

/// `UuidCreateNil(UUID の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 0 の UUID を書いて RPC_S_OK @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va,)) -> Result<Reply, End>)]
fn uuid_create_nil(ctx: &mut Ctx<'_, '_, Rpcrt4>, (out,): (Va,)) -> Result<Reply, End> {
    answer(ctx, out.get(), &NIL, RPC_S_OK)
}

/// `UuidCreateSequential(UUID の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 初期化し、[`Ticks::take`] の時刻と、プロセスで一つの番地の [`sequential`] を書いて RPC_S_UUID_LOCAL_ONLY @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va,)) -> Result<Reply, End>)]
fn uuid_create_sequential(ctx: &mut Ctx<'_, '_, Rpcrt4>, (out,): (Va,)) -> Result<Reply, End> {
    start(ctx)?;
    let now = ctx.env().host.wall().utc;
    let node = if let Some(node) = ctx.dll().node {
        node
    } else {
        let node = needs::next_guid(ctx);
        ctx.dll_mut().node = Some(node);
        node
    };
    let ticks = ctx.dll_mut().ticks.take(now);
    answer(ctx, out.get(), &sequential(ticks, node), RPC_S_UUID_LOCAL_ONLY)
}

/// 番地 `left` と `right` の UUID が同じか。番地 `status` へ RPC_S_OK を書く。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、kome の失敗なら `End`
/// - 後: 16 バイトの全てが同じなら 1、他は 0。NULL は 0 の UUID @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, u32, u32, u32) -> Result<Reply, End>)]
fn same(ctx: &mut Ctx<'_, '_, Rpcrt4>, left: u32, right: u32, status: u32) -> Result<Reply, End> {
    let left = match uuid_at(ctx, left)? {
        Ok(id) => id,
        Err(raised) => return Ok(raised),
    };
    let right = match uuid_at(ctx, right)? {
        Ok(id) => id,
        Err(raised) => return Ok(raised),
    };
    answer(ctx, status, &RPC_S_OK.to_le_bytes(), needs::equality(&left, &right))
}

/// `UuidEqual(UUID, UUID, 状態の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: [`same`] @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va, Va, Va)) -> Result<Reply, End>)]
fn uuid_equal(ctx: &mut Ctx<'_, '_, Rpcrt4>, (left, right, status): (Va, Va, Va)) -> Result<Reply, End> {
    same(ctx, left.get(), right.get(), status.get())
}

/// `UuidIsNil(UUID, 状態の出力先)`。
///
/// # 契約
/// - 拒む: 触れられない番地は access violation の答え、測っていない使い方は `Unsupported`、kome の失敗なら `End`
/// - 後: 0 の UUID との [`same`] @test(sake::guests uuid::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Rpcrt4>, (Va, Va)) -> Result<Reply, End>)]
fn uuid_is_nil(ctx: &mut Ctx<'_, '_, Rpcrt4>, (id, status): (Va, Va)) -> Result<Reply, End> {
    same(ctx, id.get(), 0, status.get())
}
