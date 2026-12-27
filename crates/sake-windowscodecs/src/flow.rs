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
use sake_windowscodecs_core::seek::{Cursor, Origin, Part, Stretch, advanced, within};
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

mod io;
mod readers;

pub(super) use io::{go, placed_at, pull, push};
use io::placed;
pub(super) use readers::{cast_off, outer_position, resets_error, spot, stream_number, unset};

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

/// 番号 `number` の流れ。
///
/// # 契約
/// - 拒む: 表に無ければ `End` (内部の不変条件の違反)
/// - 後: 流れの写し @test(sake::guests wicstream::the_default_host_matches_windows)
pub(super) fn flow(dll: &Windowscodecs, number: u32) -> Result<Flow, End> {
    dll.flows.counted_value(number).ok_or(state("流れが表に無い"))
}

/// 参照 1 の新しい流れ `flow` の番号。
///
/// # 契約
/// - 拒む: 番号が尽きれば `Limit`
/// - 後: 番号の流れは `flow` で参照は 1 @test(sake::guests wicstream::the_default_host_matches_windows)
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
#[flux_rs::spec(fn(&mut Windowscodecs, u32, Flow) -> Result<(), End>)]
pub(super) fn set_flow(dll: &mut Windowscodecs, number: u32, flow: Flow) -> Result<(), End> {
    dll.flows.counted_put(number, flow)
}

/// 番地 `addr` の流れ。
///
/// # 契約
/// - 拒む: IWICStream でも ole32 の流れでもない番地は `ForeignStream` で止まる
/// - 後: 番地の流れ @test(sake::guests wicstream::the_default_host_matches_windows)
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
pub(super) fn contents(dll: &Windowscodecs, number: u32) -> Result<Rc<[u8]>, End> {
    dll.held.get(&number).map(|held| Rc::clone(&held.bytes)).ok_or(state("流れのファイルの中身が無い"))
}

/// 流れ `tap` の大きさ (IStream::Stat)。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`、終わりより先から始まる一部は `ValueOverflow`。ファイルの流れは時刻も答えるので、呼び出し元が `times` を見て断る
/// - 後: 大きさと、時刻のある流れか @test(sake::guests wicstream::the_default_host_matches_windows)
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
            Ok((Stretch { start, size }.present(whole).ok_or(Refusal::ValueOverflow)?, times))
        }
        Flow::File(_) => Ok((u64::try_from(contents(ctx.dll(), number)?.len()).map_err(|_| Refusal::ValueOverflow)?, true)),
    }
}
