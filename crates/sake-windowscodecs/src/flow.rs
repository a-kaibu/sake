//! 流れの状態と動き (IWICStream の方法 [`super::stream`] と、流れを読むデコーダーが使う)。
//!
//! 全て Windows 実機 (guest/wicstream.golden) で測った。
//! - メモリの流れは渡した番地をそのまま読み書きし、写さない。ほかの流れの上の流れは位置を分け合い、答えもその流れのもの。
//! - ほかの流れの一部は自分の位置を持ち、読み書きの後で元の流れの位置を戻す。元の流れの大きさは使うたびに調べる。
//! - ファイルの流れは、開いている間は書き手を許さない。
//! - デコーダーは IWICStream の見える参照を増やさずに中の流れを持つので、中の流れの参照は物とは別に数える。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use std::rc::Rc;

use kome::Resource;

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::needs;
use super::objects::{Halt, Object, object, read_many, write};
use sake_windowscodecs_core::refusal::Refusal;
use sake::end::End;
use sake::guest::{Va, host_len, len32};
use sake::svc::files::FileKey;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::flow::Spot;
use sake::win::state;

#[cfg(kani)]
mod proofs;

/// 流れの中身と位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Flow {
    /// 初期化の前。
    #[save(1)]
    New,
    /// 番地 `start` からの `size` バイト。
    #[save(2)]
    Memory {
        /// 始まりの番地。
        #[save(1)]
        start: u32,
        /// バイト数。
        #[save(2)]
        size: u32,
        /// 位置 (大きさ以下)。
        #[save(3)]
        at: Spot<u32>,
    },
    /// 番地のほかの IStream (参照を一つ持つ)。
    #[save(3)]
    Over(#[save(1)] u32),
    /// 番地 `under` のほかの IStream (参照を一つ持つ) の、`start` からの `size` バイト。
    #[save(4)]
    Region {
        /// 元の流れ。
        #[save(1)]
        under: u32,
        /// 元の流れの中の始まり。
        #[save(2)]
        start: u64,
        /// バイト数。
        #[save(3)]
        size: u64,
        /// 位置。
        #[save(4)]
        at: Spot<u64>,
    },
    /// ファイル (中身は [`Held`])。値は位置。
    #[save(5)]
    File(#[save(1)] Spot<u64>),
}

/// 開いているファイルと、開いたときに読んだ中身。書き手を許さないので、開いている間は変わらない。
#[derive(Clone, Debug, Save)]
pub(super) struct Held {
    /// ファイルの表の鍵。
    #[save(1)]
    pub key: FileKey,
    /// 中身。
    #[save(2)]
    pub bytes: Rc<[u8]>,
}

/// 読み書きする流れ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Tap {
    /// IWICStream の中の流れ (番号)。
    #[save(1)]
    Inner(#[save(1)] u32),
    /// ole32 の流れ (番地)。
    #[save(2)]
    Outer(#[save(1)] u32),
    /// ゲームの流れ (番地)。デコーダーを作るときだけ呼ぶので、後の読みは扱わない。
    #[save(3)]
    Guest(#[save(1)] u32),
}

/// 移動の起点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    /// 先頭。
    Start,
    /// 今の位置。
    Here,
    /// 終わり。
    End,
}

impl Origin {
    /// IStream::Seek の起点の語。
    ///
    /// # 契約
    /// - 拒む: 3 以上は `InvalidArgument`
    /// - 後: 0 は先頭、1 は今の位置、2 は終わり @kani(wic_stream_moves) @test(sake::guests wicstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (拒む)
    pub(super) const fn of(word: u32) -> Result<Origin, Refusal> {
        match word {
            0 => Ok(Origin::Start),
            1 => Ok(Origin::Here),
            2 => Ok(Origin::End),
            3.. => Err(Refusal::InvalidArgument),
        }
    }

    /// 起点の語。
    ///
    /// # 契約
    /// - 後: [`Origin::of`] で元に戻る語 @kani(wic_stream_moves)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    const fn word(self) -> u32 {
        match self {
            Origin::Start => 0,
            Origin::Here => 1,
            Origin::End => 2,
        }
    }

    /// 位置が `at`、大きさが `size` の流れの、起点の位置。
    ///
    /// # 契約
    /// - 後: 先頭は 0、今の位置は `at`、終わりは `size` @kani(wic_stream_moves)
    ///
    /// 篩型で絞らない: 位置はどの値でも (選ぶだけ)
    const fn base(self, at: u64, size: u64) -> u64 {
        match self {
            Origin::Start => 0,
            Origin::Here => at,
            Origin::End => size,
        }
    }
}

/// `base` から符号付きの `by` だけ動いた位置。
///
/// # 契約
/// - 拒む: 0 を下回るか 2^63 以上なら `None`
/// - 後: 動いた位置 @kani(wic_stream_moves)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
const fn moved(base: u64, by: i64) -> Option<u64> {
    match base.checked_add_signed(by) {
        Some(to) if to <= i64::MAX.cast_unsigned() => Some(to),
        Some(_) | None => None,
    }
}

/// 大きさ `size` のメモリの流れの、動いた先の位置。
///
/// # 契約
/// - 拒む: 負の位置と 2^32 以上は `ValueOverflow`、終わりより先は `InvalidArgument`
/// - 後: 大きさ以下の位置 @kani(wic_memory_stream_moves) @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
pub(super) fn in_memory(origin: Origin, by: i64, at: u32, size: u32) -> Result<u32, Refusal> {
    let to = moved(origin.base(u64::from(at), u64::from(size)), by).ok_or(Refusal::ValueOverflow)?;
    let to = u32::try_from(to).map_err(|_| Refusal::ValueOverflow)?;
    if to > size { Err(Refusal::InvalidArgument) } else { Ok(to) }
}

/// 元の流れの一部の、位置と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Part {
    /// 位置。
    pub at: u64,
    /// 作ったときに頼まれた大きさ。
    pub size: u64,
    /// 元の流れに在る分の大きさ ([`present`])。
    pub present: u64,
}

impl Part {
    /// 動いた先の位置。
    ///
    /// 元の流れが頼まれた大きさに足りなければ、終わりからの移動は移動量を見ずに在る分の終わりへ動く。
    ///
    /// # 契約
    /// - 拒む: 負の位置と 2^63 以上は `ValueOverflow`、在る分の終わりより先は `ValueOutOfRange`
    /// - 後: 在る分の大きさ以下の位置 @kani(wic_stream_moves) @test(sake::guests wicstream::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    pub(super) const fn sought(self, origin: Origin, by: i64) -> Result<u64, Refusal> {
        if matches!(origin, Origin::End) && self.present < self.size {
            return Ok(self.present);
        }
        match moved(origin.base(self.at, self.size), by) {
            Some(to) if to <= self.present => Ok(to),
            Some(_) => Err(Refusal::ValueOutOfRange),
            None => Err(Refusal::ValueOverflow),
        }
    }
}

/// 元の流れの `under` バイトのうち、`start` からの `size` バイトに在る分。
///
/// # 契約
/// - 拒む: `start` が終わりより先なら `None`
/// - 後: `size` と、`start` から終わりまでの小さい方 @kani(wic_stream_moves) @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
pub(super) const fn present(start: u64, size: u64, under: u64) -> Option<u64> {
    match under.checked_sub(start) {
        Some(left) if left < size => Some(left),
        Some(_) => Some(size),
        None => None,
    }
}

/// `count` バイトを頼まれて、残り `left` バイトから読み書きする数。
///
/// # 契約
/// - 後: 小さい方 @kani(wic_stream_moves)
///
/// 篩型で絞らない: 数はどの値でも (小さい方を選ぶだけ)
const fn within(count: u32, left: u64) -> u32 {
    let [a, b, c, d, e, f, g, h] = left.to_le_bytes();
    let low = u32::from_le_bytes([a, b, c, d]);
    if u32::from_le_bytes([e, f, g, h]) == 0 && low < count { low } else { count }
}

/// 番号 `number` の流れ。
///
/// # 契約
/// - 拒む: 表に無ければ `End` (内部の不変条件の違反)
/// - 後: 流れの写し @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (拒む)
pub(super) fn flow(dll: &Windowscodecs, number: u32) -> Result<Flow, End> {
    dll.flows.counted_value(number).ok_or(state("流れが表に無い"))
}

/// 参照 1 の新しい流れ `flow` の番号。
///
/// # 契約
/// - 拒む: 番号が尽きれば `Limit`
/// - 後: 番号の流れは `flow` で参照は 1 @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: dll
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 流れはどれでも (表に載せるだけ)
#[flux_rs::spec(fn(&mut Windowscodecs, Flow) -> Result<u32, End>)]
pub(super) fn opened_flow(dll: &mut Windowscodecs, flow: Flow) -> Result<u32, End> {
    let number = dll.next_flow;
    dll.next_flow = number.checked_add(1).ok_or(End::Limit(Resource::Objects))?;
    dll.flows.counted_insert(number, flow);
    Ok(number)
}

/// 番号 `number` の流れを `flow` にする。
///
/// # 契約
/// - 拒む: 表に無ければ `End` (内部の不変条件の違反)
/// - 後: 番号の流れは `flow` @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: dll
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Windowscodecs, u32, Flow) -> Result<(), End>)]
pub(super) fn set_flow(dll: &mut Windowscodecs, number: u32, flow: Flow) -> Result<(), End> {
    dll.flows.counted_put(number, flow)
}

/// 番地 `addr` の流れ。
///
/// # 契約
/// - 拒む: IWICStream でも ole32 の流れでもない番地は `ForeignStream` で止まる
/// - 後: 番地の流れ @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn tap(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, addr: u32) -> Result<Tap, End> {
    if let Some(Object::Stream(number)) = ctx.dll().objects.kind_ref(addr) {
        return Ok(Tap::Inner(*number));
    }
    if needs::is_outer(ctx, addr) { Ok(Tap::Outer(addr)) } else { Err(unsupported(api, WindowscodecsCase::ForeignStream)) }
}

/// 流れ `tap` の参照を一つ増やす。
///
/// # 契約
/// - 拒む: 数があふれれば `End`
/// - 後: 参照が一つ増える @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 流れはどれでも (数えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap) -> Result<(), End>)]
pub(super) fn keep(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<(), End> {
    match tap {
        Tap::Inner(number) => ctx.dll_mut().flows.counted_add(number).map(|_| ()),
        Tap::Outer(addr) => needs::retain_outer(ctx, api, addr),
        Tap::Guest(_) => Err(unsupported(api, WindowscodecsCase::ForeignStream)),
    }
}

/// 流れ `tap` の参照を一つ減らす。
///
/// # 契約
/// - 拒む: 表に無ければ `End`
/// - 後: 最後の参照ならファイルを閉じ、元の IWICStream があれば、呼び出し元が参照を減らすその番地 @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを忘れた後で元の流れの参照を減らす途中で止まる
///
/// 篩型で絞らない: 流れはどれでも (数えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap) -> Result<Option<u32>, End>)]
pub(super) fn loosen(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<Option<u32>, End> {
    let number = match tap {
        Tap::Inner(number) => number,
        Tap::Outer(addr) => {
            needs::release_outer(ctx, api, addr)?;
            return Ok(None);
        }
        // ゲームの流れの参照は、消した側が流れの Release を呼んで返す ([`super::objects::drop_reference`])。
        Tap::Guest(_) => return Ok(None),
    };
    match ctx.dll_mut().flows.counted_release(number)?.1 {
        Some(Flow::Over(under) | Flow::Region { under, .. }) => {
            if needs::is_outer(ctx, under) {
                needs::release_outer(ctx, api, under)?;
                return Ok(None);
            }
            Ok(Some(under))
        }
        Some(Flow::File(_)) => {
            if let Some(held) = ctx.dll_mut().held.remove(&number) {
                needs::close_file(ctx, held.key);
            }
            Ok(None)
        }
        Some(Flow::New | Flow::Memory { .. }) | None => Ok(None),
    }
}

/// ファイルの流れ `number` の中身。
///
/// # 契約
/// - 拒む: 中身が無ければ `End` (内部の不変条件の違反)
/// - 後: 開いたときに読んだ中身 @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (拒む)
pub(super) fn contents(dll: &Windowscodecs, number: u32) -> Result<Rc<[u8]>, End> {
    dll.held.get(&number).map(|held| Rc::clone(&held.bytes)).ok_or(state("流れのファイルの中身が無い"))
}

/// 流れ `tap` の大きさ (IStream::Stat)。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`、終わりより先から始まる一部は `ValueOverflow`。ファイルの流れは時刻も答えるので、呼び出し元が `times` を見て断る
/// - 後: 大きさと、時刻のある流れか @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 流れはどれでも (拒む)
pub(super) fn extent(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<(u64, bool), Halt> {
    let number = match tap {
        Tap::Inner(number) => number,
        Tap::Outer(addr) => return Ok((u64::from(needs::outer_length(ctx, api, addr)?), false)),
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream).into()),
    };
    match flow(ctx.dll(), number)? {
        Flow::New => Err(Refusal::NotInitialized.into()),
        Flow::Memory { size, .. } => Ok((u64::from(size), false)),
        Flow::Over(under) => extent(ctx, api, self::tap(ctx, api, under)?),
        Flow::Region { under, start, size, .. } => {
            let (whole, times) = extent(ctx, api, self::tap(ctx, api, under)?)?;
            Ok((present(start, size, whole).ok_or(Refusal::ValueOverflow)?, times))
        }
        Flow::File(_) => Ok((u64::try_from(contents(ctx.dll(), number)?.len()).map_err(|_| Refusal::ValueOverflow)?, true)),
    }
}

/// 決まっている位置。
///
/// # 契約
/// - 拒む: 絵の読み手だけが知る位置は `AdriftStream` で止まる
/// - 後: 先頭からのバイト数 @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
fn placed<T: Copy>(spot: Spot<T>, api: &'static str) -> Result<T, End> {
    spot.known().ok_or(unsupported(api, WindowscodecsCase::AdriftStream))
}

/// 起点が今の位置のときだけ使う位置。
///
/// # 契約
/// - 拒む: 起点が今の位置で、絵の読み手だけが知る位置なら `AdriftStream` で止まる
/// - 後: 起点が今の位置なら位置、ほかは 0 @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
fn here<T: Copy + Default>(spot: Spot<T>, origin: Origin, api: &'static str) -> Result<T, End> {
    if matches!(origin, Origin::Here) { placed(spot, api) } else { Ok(T::default()) }
}

/// 流れ `tap` の位置を動かす (IStream::Seek)。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`。動けない位置は流れごとの答え ([`in_memory`]・[`Part::sought`]・`SeekError`・`NegativeSeek`)
/// - 後: 動いた後の位置。ファイルの流れだけは、断るときに最後のエラーを ERROR_NEGATIVE_SEEK にする @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。位置は変えない
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, Origin, i64) -> Result<u64, Halt>)]
pub(super) fn go(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, origin: Origin, by: i64) -> Result<u64, Halt> {
    let number = match tap {
        Tap::Inner(number) => number,
        Tap::Outer(addr) => {
            // ole32 の流れは移動量の上の語を見ない。
            let [a, b, c, d, ..] = by.to_le_bytes();
            let to = needs::seek_outer(ctx, api, addr, u32::from_le_bytes([a, b, c, d]), origin.word())?;
            return Ok(u64::from(to.ok_or(Refusal::SeekError)?));
        }
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream).into()),
    };
    let (flow, to) = match flow(ctx.dll(), number)? {
        Flow::New => return Err(Refusal::NotInitialized.into()),
        Flow::Over(under) => {
            let under = self::tap(ctx, api, under)?;
            return go(ctx, api, under, origin, by);
        }
        Flow::Memory { start, size, at } => {
            let at = in_memory(origin, by, here(at, origin, api)?, size)?;
            (Flow::Memory { start, size, at: Spot::At(at) }, u64::from(at))
        }
        Flow::Region { under, start, size, at } => {
            let whole = extent(ctx, api, self::tap(ctx, api, under)?)?.0;
            let at = Part { at: here(at, origin, api)?, size, present: present(start, size, whole).absent(Absent::PastEnd, 0) }.sought(origin, by)?;
            (Flow::Region { under, start, size, at: Spot::At(at) }, at)
        }
        Flow::File(at) => {
            let size = extent(ctx, api, tap)?.0;
            let Some(at) = moved(origin.base(here(at, origin, api)?, size), by) else {
                ctx.set_last_error(WinError::code::<131>())?;
                return Err(Refusal::NegativeSeek.into());
            };
            (Flow::File(Spot::At(at)), at)
        }
    };
    set_flow(ctx.dll_mut(), number, flow)?;
    Ok(to)
}

/// 流れの一部を読み書きする間だけ、元の流れの位置を `to` へ動かす。
///
/// # 契約
/// - 拒む: [`go`] の拒むもの
/// - 後: 元の流れの前の位置。位置は `to` @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 元の流れを動かす途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, u64) -> Result<u64, Halt>)]
fn borrowed(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, to: u64) -> Result<u64, Halt> {
    let before = go(ctx, api, tap, Origin::Here, 0)?;
    placed_at(ctx, api, tap, to)?;
    Ok(before)
}

/// 流れ `tap` の位置を先頭から `to` にする。
///
/// # 契約
/// - 拒む: [`go`] の拒むもの
/// - 後: 位置は `to` @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 元の流れを動かす途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, u64) -> Result<(), Halt>)]
pub(super) fn placed_at(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, to: u64) -> Result<(), Halt> {
    go(ctx, api, tap, Origin::Start, i64::try_from(to).map_err(|_| Refusal::ValueOverflow)?).map(|_| ())
}

/// 流れ `tap` の位置から `count` バイトまでを読み、位置を進める (ISequentialStream::Read)。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`。メモリの流れの番地を読めなければ access violation の答え
/// - 後: 位置から終わりまでの、`count` までのバイト。ファイルの流れは最後のエラーを 0 にする @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 元の流れの位置を動かした後で止まる
///
/// 篩型で絞らない: 数はどの値でも (終わりまでを読む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, u32) -> Result<Vec<u8>, Halt>)]
pub(super) fn pull(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, count: u32) -> Result<Vec<u8>, Halt> {
    let number = match tap {
        Tap::Inner(number) => number,
        Tap::Outer(addr) => return Ok(needs::read_outer(ctx, api, addr, count)?),
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream).into()),
    };
    match flow(ctx.dll(), number)? {
        Flow::New => Err(Refusal::NotInitialized.into()),
        Flow::Over(under) => {
            let under = self::tap(ctx, api, under)?;
            pull(ctx, api, under, count)
        }
        Flow::Memory { start, size, at } => {
            let at = placed(at, api)?;
            let len = within(count, u64::from(size.saturating_sub(at)));
            let bytes = read_many(ctx, Va::new(start.wrapping_add(at)), host_len(len))?;
            set_flow(ctx.dll_mut(), number, Flow::Memory { start, size, at: Spot::At(at.saturating_add(len)) })?;
            Ok(bytes)
        }
        Flow::Region { under, start, size, at } => {
            let (source, at) = (self::tap(ctx, api, under)?, placed(at, api)?);
            let left = present(start, size, extent(ctx, api, source)?.0).absent(Absent::PastEnd, 0).saturating_sub(at);
            let len = within(count, left);
            if len == 0 {
                return Ok(Vec::new());
            }
            let before = borrowed(ctx, api, source, start.saturating_add(at))?;
            let bytes = pull(ctx, api, source, len)?;
            placed_at(ctx, api, source, before)?;
            set_flow(ctx.dll_mut(), number, Flow::Region { under, start, size, at: Spot::At(at.saturating_add(u64::from(len))) })?;
            Ok(bytes)
        }
        Flow::File(at) => {
            let (bytes, at) = (contents(ctx.dll(), number)?, placed(at, api)?);
            let from = usize::try_from(at).ok().and_then(|from| bytes.get(from..)).absent_default(Absent::PastEnd);
            let read = from.get(..host_len(count)).absent(Absent::PastEnd, from).to_vec();
            let len = len32(read.len()).ok_or(state("流れから読んだ長さ"))?;
            set_flow(ctx.dll_mut(), number, Flow::File(Spot::At(at.saturating_add(u64::from(len)))))?;
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(read)
        }
    }
}

/// 流れ `tap` の位置へ、番地 `from` の `count` バイトを書き、位置を進める (ISequentialStream::Write)。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`、メモリの終わりを越えれば何も書かずに `MediumFull`、読むために開いたファイルは最後のエラーを 5 にして `AccessDenied`。番地を読めなければ access violation の答え
/// - 後: 書いた数。一部の流れは頼まれた大きさまでで、元の流れが足りなければ伸ばす @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 元の流れの位置を動かした後で止まる
///
/// 篩型で絞らない: 番地と数はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, Va, u32) -> Result<u32, Halt>)]
pub(super) fn push(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, from: Va, count: u32) -> Result<u32, Halt> {
    let number = match tap {
        Tap::Inner(number) => number,
        Tap::Outer(addr) => {
            let bytes = read_many(ctx, from, host_len(count))?;
            needs::write_outer(ctx, api, addr, &bytes)?;
            return Ok(count);
        }
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream).into()),
    };
    match flow(ctx.dll(), number)? {
        Flow::New => Err(Refusal::NotInitialized.into()),
        Flow::Over(under) => {
            let under = self::tap(ctx, api, under)?;
            push(ctx, api, under, from, count)
        }
        Flow::Memory { start, size, at } => {
            let at = placed(at, api)?;
            if count > size.saturating_sub(at) {
                return Err(Refusal::MediumFull.into());
            }
            let bytes = read_many(ctx, from, host_len(count))?;
            write(ctx, Va::new(start.wrapping_add(at)), &bytes)?;
            set_flow(ctx.dll_mut(), number, Flow::Memory { start, size, at: Spot::At(at.saturating_add(count)) })?;
            Ok(count)
        }
        Flow::Region { under, start, size, at } => {
            let at = placed(at, api)?;
            let len = within(count, size.saturating_sub(at));
            if len == 0 {
                return Ok(0);
            }
            let source = self::tap(ctx, api, under)?;
            let before = borrowed(ctx, api, source, start.saturating_add(at))?;
            let done = push(ctx, api, source, from, len)?;
            placed_at(ctx, api, source, before)?;
            set_flow(ctx.dll_mut(), number, Flow::Region { under, start, size, at: Spot::At(at.saturating_add(u64::from(done))) })?;
            Ok(done)
        }
        Flow::File(_) => {
            ctx.set_last_error(WinError::ACCESS_DENIED)?;
            Err(Refusal::AccessDenied.into())
        }
    }
}

/// 流れ `tap` がそのまま重なる、ole32 の流れの今の位置。
///
/// # 契約
/// - 拒む: 底が ole32 の流れでなければ `None`
/// - 後: 底の流れの位置 @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 流れはどれでも (たどるだけ)
pub(super) fn outer_position(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<Option<u64>, End> {
    match tap {
        Tap::Outer(addr) => Ok(Some(u64::from(placed(needs::outer_spot(ctx, api, addr)?, api)?))),
        Tap::Guest(_) => Err(unsupported(api, WindowscodecsCase::ForeignStream)),
        Tap::Inner(number) => match flow(ctx.dll(), number)? {
            Flow::Over(under) => outer_position(ctx, api, self::tap(ctx, api, under)?),
            Flow::New | Flow::Memory { .. } | Flow::Region { .. } | Flow::File(_) => Ok(None),
        },
    }
}

/// 初期化の前の `number` の流れであること。
///
/// # 契約
/// - 拒む: 初期化した後なら `WrongState`
/// - 後: 流れは初期化の前 @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (拒む)
pub(super) fn unset(ctx: &Ctx<'_, '_, Windowscodecs>, number: u32) -> Result<(), Halt> {
    match flow(ctx.dll(), number)? {
        Flow::New => Ok(()),
        Flow::Memory { .. } | Flow::Over(_) | Flow::Region { .. } | Flow::File(_) => Err(Refusal::WrongState.into()),
    }
}

/// IWICStream `this` の中の流れの番号。
///
/// # 契約
/// - 拒む: IWICStream でなければ `NotWicObject` で止まる
/// - 後: 流れの番号 @test(sake::guests wicstream::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
pub(super) fn stream_number(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<u32, End> {
    if let Object::Stream(number) = object(ctx, api, this)? { Ok(*number) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// 流れ `tap` の位置を読む。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`
/// - 後: 位置。絵の読み手だけが知る所なら、その読み手 @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 流れはどれでも (たどるだけ)
pub(super) fn spot(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<Spot<u64>, Halt> {
    let near = match tap {
        Tap::Outer(addr) => needs::outer_spot(ctx, api, addr)?,
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream).into()),
        Tap::Inner(number) => match flow(ctx.dll(), number)? {
            Flow::New => return Err(Refusal::NotInitialized.into()),
            Flow::Over(under) => return spot(ctx, api, self::tap(ctx, api, under)?),
            Flow::Memory { at, .. } => at,
            Flow::Region { at, .. } | Flow::File(at) => return Ok(at),
        },
    };
    Ok(match near {
        Spot::At(at) => Spot::At(u64::from(at)),
        Spot::Adrift(reader) => Spot::Adrift(reader),
    })
}

/// 流れ `tap` の位置を、番号 `reader` の読み手だけが知る所にする。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`
/// - 後: 位置は `reader` の読み終えた所 @test(sake::guests wicframe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを書く途中で止まる
///
/// 篩型で絞らない: 流れはどれでも (たどるだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, u32) -> Result<(), Halt>)]
pub(super) fn cast_off(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, reader: u32) -> Result<(), Halt> {
    let number = match tap {
        Tap::Inner(number) => number,
        Tap::Outer(addr) => return Ok(needs::cast_off_outer(ctx, api, addr, reader)?),
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream).into()),
    };
    let flow = match flow(ctx.dll(), number)? {
        Flow::New => return Err(Refusal::NotInitialized.into()),
        Flow::Over(under) => {
            let under = self::tap(ctx, api, under)?;
            return cast_off(ctx, api, under, reader);
        }
        Flow::Memory { start, size, .. } => Flow::Memory { start, size, at: Spot::Adrift(reader) },
        Flow::Region { under, start, size, .. } => Flow::Region { under, start, size, at: Spot::Adrift(reader) },
        Flow::File(_) => Flow::File(Spot::Adrift(reader)),
    };
    Ok(set_flow(ctx.dll_mut(), number, flow)?)
}

/// 流れ `tap` を読むと、最後のエラーが変わりうるか。
///
/// # 契約
/// - 拒む: 流れが表に無ければ `End`
/// - 後: 底がゲストのメモリなら偽、ファイルと ole32 の流れなら真 @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 流れはどれでも (たどるだけ)
pub(super) fn resets_error(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<bool, End> {
    let number = match tap {
        Tap::Outer(_) => return Ok(true),
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream)),
        Tap::Inner(number) => number,
    };
    match flow(ctx.dll(), number)? {
        Flow::New | Flow::Memory { .. } => Ok(false),
        Flow::File(_) => Ok(true),
        Flow::Over(under) | Flow::Region { under, .. } => resets_error(ctx, api, self::tap(ctx, api, under)?),
    }
}
