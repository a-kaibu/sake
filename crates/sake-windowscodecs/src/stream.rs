//! IWICStream。
//!
//! 全て Windows 実機 (guest/wicstream.golden) で測った。流れの状態と読み書きの決まりは [`super::flow`]。
//! - Revert・LockRegion・UnlockRegion・Clone・CopyTo・SetSize は、初期化の前でも引数が NULL でも E_NOTIMPL。
//! - Commit は旗によらず S_OK。Stat は旗を見ず、名前はいつも NULL。
//! - 初期化は一度だけ。断られた初期化は数えない。

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::file::{Purpose, opened};
use super::flow::{self, Flow, Tap};
use sake_windowscodecs_core::seek::Origin;
use super::needs;
use super::objects::{Halt, add_ref, given, query_interface, release, settled, write};
use super::hresult::code;
use sake_windowscodecs_core::refusal::Refusal;
use sake::end::End;
use sake::guest::{Va, len32};
use sake::win::api::{Dll, api, unsupported};
use sake::win::args::{AccessMask, ComObject, DataLength, Flags, Offset, SeekOrigin};
use sake::win::ctx::Ctx;
use sake::win::ole32::flow::Spot;
use sake::win::ole32::com::{Interface, S_OK, Slot};
use sake::win::{Reply, state};

/// IWICStream (IStream の並びの後に、wincodec.h の宣言の順)。
pub static IWICSTREAM: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICStream",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Read", stream_read)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Write", stream_write)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Seek", stream_seek)),
        Slot::Api(api!(Windowscodecs, "IWICStream::SetSize", stream_set_size)),
        Slot::Api(api!(Windowscodecs, "IWICStream::CopyTo", stream_copy_to)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Commit", stream_commit)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Revert", stream_revert)),
        Slot::Api(api!(Windowscodecs, "IWICStream::LockRegion", stream_lock_region)),
        Slot::Api(api!(Windowscodecs, "IWICStream::UnlockRegion", stream_unlock_region)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Stat", stream_stat)),
        Slot::Api(api!(Windowscodecs, "IWICStream::Clone", stream_clone)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromIStream", from_stream)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromFilename", from_filename)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromMemory", from_memory)),
        Slot::Api(api!(Windowscodecs, "IWICStream::InitializeFromIStreamRegion", from_region)),
    ],
};

/// 出力先 `out` が NULL でなければ `bytes` を書く。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: NULL なら何もしない。他は `bytes` を書いた @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, Va, &[u8]) -> Result<(), Halt>)]
fn told(ctx: &mut Ctx<'_, '_, Windowscodecs>, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    if out.get() == 0 { Ok(()) } else { write(ctx, out, bytes) }
}

/// ISequentialStream::Read。
///
/// # 契約
/// - 拒む: IWICStream でない物と、測っていない流れの上なら `End`。書けなければ access violation
/// - 後: 置き場の NULL は 0 バイトでも E_INVALIDARG、初期化の前は WINCODEC_ERR_NOTINITIALIZED (読んだ数は書かない)。他は終わりまでの `count` バイトまでを写し、読んだ数を (出力先が NULL でなければ) 書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_stream_moves)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を進めた後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
fn stream_read(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IWICStream::Read";
    let tap = Tap::Inner(flow::stream_number(ctx, API, this.0)?);
    settled(given(buffer).and_then(|()| {
        let bytes = flow::pull(ctx, API, tap, count.0)?;
        let len = len32(bytes.len()).ok_or(state("流れから読んだ長さ"))?;
        if !bytes.is_empty() {
            write(ctx, buffer, &bytes)?;
        }
        told(ctx, done, &len.to_le_bytes())
    }))
}

/// ISequentialStream::Write。
///
/// # 契約
/// - 拒む: IWICStream でない物と、測っていない流れの上なら `End`。読めないか書けなければ access violation
/// - 後: 入れ物の NULL は 0 バイトでも E_INVALIDARG、断りは [`flow::push`] (書いた数は書かない)。他は書いた数を (出力先が NULL でなければ) 書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_stream_moves)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れへ書いた後で数を書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
fn stream_write(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IWICStream::Write";
    let tap = Tap::Inner(flow::stream_number(ctx, API, this.0)?);
    settled(given(buffer).and_then(|()| {
        let len = flow::push(ctx, API, tap, buffer, count.0)?;
        told(ctx, done, &len.to_le_bytes())
    }))
}

/// IStream::Seek。
///
/// # 契約
/// - 拒む: IWICStream でない物と、測っていない流れの上なら `End`。書けなければ access violation
/// - 後: 初期化の前は WINCODEC_ERR_NOTINITIALIZED、知らない起点は E_INVALIDARG、動けない位置は [`flow::go`] の答え (ole32 の流れの上なら、断るときも今の位置を書く)。他は動いた後の位置を (出力先が NULL でなければ) 64 ビットで書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_stream_moves)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 動かした後で位置を書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End>)]
fn stream_seek(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, low, high, origin, out): (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End> {
    const API: &str = "IWICStream::Seek";
    let number = flow::stream_number(ctx, API, this.0)?;
    if flow::flow(ctx.dll(), number)? == Flow::New {
        return Ok(Reply::Return(code(Refusal::NotInitialized)));
    }
    let origin = match Origin::of(origin.0) {
        Ok(origin) => origin,
        Err(refusal) => return Ok(Reply::Return(code(refusal))),
    };
    let tap = Tap::Inner(number);
    match flow::go(ctx, API, tap, origin, joined(low.0, high.0).cast_signed()) {
        Ok(at) => settled(told(ctx, out, &at.to_le_bytes())),
        Err(Halt::Answer(answer)) => match flow::outer_position(ctx, API, tap)? {
            Some(at) => match told(ctx, out, &at.to_le_bytes()) {
                Ok(()) => Ok(answer),
                Err(halt) => settled(Err(halt)),
            },
            None => Ok(answer),
        },
        Err(Halt::End(end)) => Err(end),
    }
}

/// 二つの語の 64 ビットの数。
///
/// # 契約
/// - 後: `low` が下の 32 ビット、`high` が上の 32 ビット @kani(wic_stream_moves)
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
pub(super) const fn joined(low: u32, high: u32) -> u64 {
    let ([a, b, c, d], [e, f, g, h]) = (low.to_le_bytes(), high.to_le_bytes());
    u64::from_le_bytes([a, b, c, d, e, f, g, h])
}

/// 流れの状態に触れず、いつも E_NOTIMPL を返す方法。
///
/// # 契約
/// - 拒む: IWICStream でない物なら `End`
/// - 後: E_NOTIMPL @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
fn never(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<Reply, End> {
    flow::stream_number(ctx, api, this)?;
    Ok(Reply::Return(code(Refusal::NotImplemented)))
}

/// IStream::SetSize。
///
/// # 契約
/// - 拒む: IWICStream でない物なら `End`
/// - 後: 大きさによらず E_NOTIMPL。何も変えない @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Offset, Offset)) -> Result<Reply, End>)]
fn stream_set_size(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, ..): (ComObject, Offset, Offset)) -> Result<Reply, End> {
    never(ctx, "IWICStream::SetSize", this.0)
}

/// IStream::CopyTo。
///
/// # 契約
/// - 拒む: IWICStream でない物なら `End`
/// - 後: 引数によらず E_NOTIMPL。何も変えない @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Offset, Offset, Va, Va)) -> Result<Reply, End>)]
fn stream_copy_to(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, ..): (ComObject, ComObject, Offset, Offset, Va, Va)) -> Result<Reply, End> {
    never(ctx, "IWICStream::CopyTo", this.0)
}

/// IStream::Commit。
///
/// # 契約
/// - 拒む: IWICStream でない物なら `End`
/// - 後: 初期化の前は WINCODEC_ERR_NOTINITIALIZED、他は旗によらず S_OK。何も変えない @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Flags)) -> Result<Reply, End>)]
fn stream_commit(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, _flags): (ComObject, Flags)) -> Result<Reply, End> {
    let number = flow::stream_number(ctx, "IWICStream::Commit", this.0)?;
    let unset = flow::flow(ctx.dll(), number)? == Flow::New;
    Ok(Reply::Return(if unset { code(Refusal::NotInitialized) } else { S_OK }))
}

/// IStream::Revert。
///
/// # 契約
/// - 拒む: IWICStream でない物なら `End`
/// - 後: E_NOTIMPL。何も変えない @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject,)) -> Result<Reply, End>)]
fn stream_revert(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this,): (ComObject,)) -> Result<Reply, End> {
    never(ctx, "IWICStream::Revert", this.0)
}

/// IStream::LockRegion。
///
/// # 契約
/// - 拒む: IWICStream でない物なら `End`
/// - 後: 引数によらず E_NOTIMPL。何も変えない @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End>)]
fn stream_lock_region(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, ..): (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End> {
    never(ctx, "IWICStream::LockRegion", this.0)
}

/// IStream::UnlockRegion。
///
/// # 契約
/// - 拒む: IWICStream でない物なら `End`
/// - 後: 引数によらず E_NOTIMPL。何も変えない @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End>)]
fn stream_unlock_region(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, ..): (ComObject, Offset, Offset, Offset, Offset, Flags)) -> Result<Reply, End> {
    never(ctx, "IWICStream::UnlockRegion", this.0)
}

/// IStream::Clone。
///
/// # 契約
/// - 拒む: IWICStream でない物なら `End`
/// - 後: 出力先によらず E_NOTIMPL。何も変えない @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va)) -> Result<Reply, End>)]
fn stream_clone(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, _out): (ComObject, Va)) -> Result<Reply, End> {
    never(ctx, "IWICStream::Clone", this.0)
}

/// IStream::Stat。
///
/// # 契約
/// - 拒む: IWICStream でない物と、ファイルの流れ (時刻を持つ) なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、断りは [`flow::extent`]。他は旗によらず、種類と大きさの他が 0 の STATSTG を書いて S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(ole_stream_status)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
fn stream_stat(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IWICStream::Stat";
    let tap = Tap::Inner(flow::stream_number(ctx, API, this.0)?);
    settled(given(out).and_then(|()| flow::extent(ctx, API, tap)).and_then(|(size, times)| {
        if times {
            return Err(unsupported(API, WindowscodecsCase::FileStreamTimes).into());
        }
        let size = u32::try_from(size).map_err(|_| state("流れの大きさ"))?;
        write(ctx, out, &sake::win::ole32::stream::status(size))
    }))
}

/// 流れ `number` を、ほかの流れを持つ `flow` で初期化する。
///
/// # 契約
/// - 拒む: IWICStream でも ole32 の流れでもない `under` は `ForeignStream` で止まる
/// - 後: `under` の見える参照が一つ増え、流れは `flow` @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で流れを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32, Flow) -> Result<(), End>)]
fn laid_over(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, number: u32, under: u32, flow: Flow) -> Result<(), End> {
    match flow::tap(ctx, api, under)? {
        Tap::Inner(_) => super::objects::retain(ctx, api, under).map(|_| ())?,
        Tap::Outer(_) => needs::retain_outer(ctx, api, under)?,
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream)),
    }
    flow::set_flow(ctx.dll_mut(), number, flow)
}

/// IWICStream::InitializeFromIStream。
///
/// # 契約
/// - 拒む: IWICStream でない物と、ゲストの作った IStream なら `End`
/// - 後: 二度目は WINCODEC_ERR_WRONGSTATE、流れの NULL は E_INVALIDARG。他は流れに参照を足し、位置を分け合う流れにして S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject)) -> Result<Reply, End>)]
fn from_stream(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under): (ComObject, ComObject)) -> Result<Reply, End> {
    const API: &str = "IWICStream::InitializeFromIStream";
    let number = flow::stream_number(ctx, API, this.0)?;
    settled(flow::unset(ctx, number).and_then(|()| given(Va::new(under.0))).and_then(|()| Ok(laid_over(ctx, API, number, under.0, Flow::Over(under.0))?)))
}

/// IWICStream::InitializeFromMemory。
///
/// # 契約
/// - 拒む: IWICStream でない物なら `End`
/// - 後: 番地の NULL は大きさが 0 でも E_INVALIDARG、二度目は WINCODEC_ERR_WRONGSTATE。他は番地からの `size` バイトの流れにして S_OK (写さない) @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, DataLength)) -> Result<Reply, End>)]
fn from_memory(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, start, size): (ComObject, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "IWICStream::InitializeFromMemory";
    let number = flow::stream_number(ctx, API, this.0)?;
    settled(given(start).and_then(|()| flow::unset(ctx, number)).and_then(|()| Ok(flow::set_flow(ctx.dll_mut(), number, Flow::Memory { start: start.get(), size: size.0, at: Spot::At(0) })?)))
}

/// IWICStream::InitializeFromIStreamRegion。
///
/// # 契約
/// - 拒む: IWICStream でない物と、ゲストの作った IStream なら `End`
/// - 後: 流れの NULL は ERROR_INVALID_HANDLE の HRESULT、二度目は WINCODEC_ERR_WRONGSTATE。他は流れに参照を足し、`start` からの `size` バイト (64 ビット) の、自分の位置を持つ流れにして S_OK。元の流れに在るかは見ない @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_stream_moves)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照を増やした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, ComObject, Offset, Offset, DataLength, Offset)) -> Result<Reply, End>)]
fn from_region(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, under, start, start_high, size, size_high): (ComObject, ComObject, Offset, Offset, DataLength, Offset)) -> Result<Reply, End> {
    const API: &str = "IWICStream::InitializeFromIStreamRegion";
    let number = flow::stream_number(ctx, API, this.0)?;
    if under.0 == 0 {
        return Ok(Reply::Return(code(Refusal::InvalidHandle)));
    }
    let region = Flow::Region { under: under.0, start: joined(start.0, start_high.0), size: joined(size.0, size_high.0), at: Spot::At(0) };
    settled(flow::unset(ctx, number).and_then(|()| Ok(laid_over(ctx, API, number, under.0, region)?)))
}

/// IWICStream::InitializeFromFilename。
///
/// # 契約
/// - 拒む: IWICStream でない物と、[`opened`] の拒むものなら `End`
/// - 後: 名前の NULL は E_INVALIDARG、二度目は WINCODEC_ERR_WRONGSTATE。他は [`opened`] の答えで、ファイルを読み終えたらその上の流れにして S_OK @test(sake::guests wicstream::the_default_host_matches_windows) @kani(wic_refusals_are_failures)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, AccessMask)) -> Result<Reply, End>)]
fn from_filename(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, name, access): (ComObject, Va, AccessMask)) -> Result<Reply, End> {
    const API: &str = "IWICStream::InitializeFromFilename";
    let number = flow::stream_number(ctx, API, this.0)?;
    match given(name).and_then(|()| flow::unset(ctx, number)) {
        Ok(()) => opened(ctx, name, access.0, Purpose::Stream(number)),
        Err(halt) => settled(Err(halt)),
    }
}
