//! 流れの移動と読み書き。

use crate::disk::Put;
use super::*;

/// 決まっている位置。
///
/// # 契約
/// - 拒む: 絵の読み手だけが知る位置は `AdriftStream` で止まる
/// - 後: 先頭からのバイト数 @test(sake::guests wicstream::the_default_host_matches_windows)
pub(super) fn placed<T: Copy>(spot: Spot<T>, api: &'static str) -> Result<T, End> {
    spot.known().ok_or(unsupported(api, WindowscodecsCase::AdriftStream))
}

/// 起点が今の位置のときだけ使う位置。
///
/// # 契約
/// - 拒む: 起点が今の位置で、絵の読み手だけが知る位置なら `AdriftStream` で止まる
/// - 後: 起点が今の位置なら位置、ほかは 0 @test(sake::guests wicstream::the_default_host_matches_windows)
pub(super) fn here<T: Copy + Default>(spot: Spot<T>, origin: Origin, api: &'static str) -> Result<T, End> {
    if matches!(origin, Origin::Here) { placed(spot, api) } else { Ok(T::default()) }
}

/// 流れ `tap` の位置を動かす (IStream::Seek)。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`。動けない位置は流れごとの答え ([`in_memory`]・[`Part::sought`]・`SeekError`・`NegativeSeek`)
/// - 後: 動いた後の位置。ファイルの流れだけは、断るときに最後のエラーを ERROR_NEGATIVE_SEEK にする @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる。位置は変えない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, Origin, i64) -> Result<u64, Halt>)]
pub(crate) fn go(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, origin: Origin, by: i64) -> Result<u64, Halt> {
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
            let at = Cursor { at: here(at, origin, api)?, size }.sought(origin, by)?;
            (Flow::Memory { start, size, at: Spot::At(at) }, u64::from(at))
        }
        Flow::Region { under, start, size, at } => {
            let whole = extent(ctx, api, self::tap(ctx, api, under)?)?.0;
            let at = Part { at: here(at, origin, api)?, size, present: Stretch { start, size }.present(whole).absent(Absent::PastEnd, 0) }.sought(origin, by)?;
            (Flow::Region { under, start, size, at: Spot::At(at) }, at)
        }
        Flow::File(at) => {
            let from = here(at, origin, api)?;
            let at = in_file(ctx, api, tap, from, (origin, by))?;
            (Flow::File(Spot::At(at)), at)
        }
        Flow::Out(at) => {
            let at = in_file(ctx, api, tap, at, (origin, by))?;
            (Flow::Out(at), at)
        }
    };
    set_flow(ctx.dll_mut(), number, flow)?;
    Ok(to)
}

/// ファイルの流れの位置 `at` から動いた先。負になれば、最後のエラーを ERROR_NEGATIVE_SEEK にして断る。
fn in_file(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, at: u64, (origin, by): (Origin, i64)) -> Result<u64, Halt> {
    let size = extent(ctx, api, tap)?.0;
    let Some(at) = (Part { at, size, present: size }).reached(origin, by) else {
        ctx.set_last_error(WinError::code::<131>())?;
        return Err(Refusal::NegativeSeek.into());
    };
    Ok(at)
}

/// 流れの一部を読み書きする間だけ、元の流れの位置を `to` へ動かす。
///
/// # 契約
/// - 拒む: [`go`] の拒むもの
/// - 後: 元の流れの前の位置。位置は `to` @test(sake::guests wicstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, u64) -> Result<u64, Halt>)]
pub(super) fn borrowed(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, to: u64) -> Result<u64, Halt> {
    let before = go(ctx, api, tap, Origin::Here, 0)?;
    placed_at(ctx, api, tap, to)?;
    Ok(before)
}

/// 流れ `tap` の位置を先頭から `to` にする。
///
/// # 契約
/// - 拒む: [`go`] の拒むもの
/// - 後: 位置は `to` @test(sake::guests wicstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, u64) -> Result<(), Halt>)]
pub(crate) fn placed_at(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, to: u64) -> Result<(), Halt> {
    go(ctx, api, tap, Origin::Start, i64::try_from(to).map_err(|_| Refusal::ValueOverflow)?).map(|_| ())
}

/// 流れ `tap` の位置から `count` バイトまでを読み、位置を進める (ISequentialStream::Read)。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`。メモリの流れの番地を読めなければ access violation の答え
/// - 後: 位置から終わりまでの、`count` までのバイト。ファイルの流れは最後のエラーを 0 にする @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 元の流れの位置を動かした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, u32) -> Result<Vec<u8>, Halt>)]
pub(crate) fn pull(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, count: u32) -> Result<Vec<u8>, Halt> {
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
            let cursor = Cursor { at: placed(at, api)?, size };
            let len = within(count, u64::from(cursor.left()));
            let bytes = read_many(ctx, Va::new(cursor.address(start)), host_len(len))?;
            set_flow(ctx.dll_mut(), number, Flow::Memory { start, size, at: Spot::At(cursor.advanced(len)) })?;
            Ok(bytes)
        }
        Flow::Region { under, start, size, at } => {
            let (source, at) = (self::tap(ctx, api, under)?, placed(at, api)?);
            let stretch = Stretch { start, size };
            let present = stretch.present(extent(ctx, api, source)?.0).absent(Absent::PastEnd, 0);
            let left = Part { at, size, present }.left();
            let len = within(count, left);
            if len == 0 {
                return Ok(Vec::new());
            }
            let before = borrowed(ctx, api, source, stretch.position(at))?;
            let bytes = pull(ctx, api, source, len)?;
            placed_at(ctx, api, source, before)?;
            set_flow(ctx.dll_mut(), number, Flow::Region { under, start, size, at: Spot::At(advanced(at, len)) })?;
            Ok(bytes)
        }
        Flow::File(at) => {
            let (bytes, at) = (contents(ctx.dll(), number)?, placed(at, api)?);
            let from = usize::try_from(at).ok().and_then(|from| bytes.get(from..)).absent_default(Absent::PastEnd);
            let read = from.get(..host_len(count)).absent(Absent::PastEnd, from).to_vec();
            let len = len32(read.len()).ok_or(state("流れから読んだ長さ"))?;
            set_flow(ctx.dll_mut(), number, Flow::File(Spot::At(advanced(at, len))))?;
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(read)
        }
        Flow::Out(_) => {
            ctx.set_last_error(WinError::ACCESS_DENIED)?;
            Err(Refusal::AccessDenied.into())
        }
    }
}

/// 書く中身の在りか。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Source<'a> {
    /// ゲストのメモリの番地からの `count` バイト。
    Guest {
        /// 番地。
        from: Va,
        /// バイト数。
        count: u32,
    },
    /// DLL の作ったバイト。
    Made(&'a [u8]),
}

impl Source<'_> {
    /// バイト数。
    fn len(self) -> Result<u32, Halt> {
        match self {
            Source::Guest { count, .. } => Ok(count),
            Source::Made(bytes) => Ok(len32(bytes.len()).ok_or(Refusal::ValueOverflow)?),
        }
    }

    /// 先頭から `count` バイト。
    fn first(self, ctx: &mut Ctx<'_, '_, Windowscodecs>, count: u32) -> Result<Vec<u8>, Halt> {
        match self {
            Source::Guest { from, .. } => read_many(ctx, from, host_len(count)),
            Source::Made(bytes) => Ok(bytes.get(..host_len(count)).ok_or(state("流れへ書く長さ"))?.to_vec()),
        }
    }

    /// 先頭から `count` バイトだけの在りか。
    fn cut(self, count: u32) -> Result<Self, Halt> {
        Ok(match self {
            Source::Guest { from, .. } => Source::Guest { from, count },
            Source::Made(bytes) => Source::Made(bytes.get(..host_len(count)).ok_or(state("流れへ書く長さ"))?),
        })
    }
}

/// 流れ `tap` の位置へ、番地 `from` の `count` バイトを書き、位置を進める (ISequentialStream::Write)。
///
/// # 契約
/// - 拒む: [`put_from`] の拒むもの
/// - 後: 書いた数と、ファイルへ書くならその中身 @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 元の流れの位置を動かした後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, Va, u32) -> Result<(u32, Option<Put>), Halt>)]
pub(crate) fn push(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, from: Va, count: u32) -> Result<(u32, Option<Put>), Halt> {
    put_from(ctx, api, tap, Source::Guest { from, count })
}

/// 流れ `tap` の位置へ `bytes` の全てを書く。
///
/// # 契約
/// - 拒む: [`put_from`] の拒むもの。一部の流れに全ては入らなければ `ForeignStream` で止まる (Windows の答えを測っていない)
/// - 後: 位置は書いた分だけ進む。ファイルへ書くならその中身を返す @test(sake::guests wicencbmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 元の流れの位置を動かした後で止まる
pub(crate) fn write_all(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, bytes: &[u8]) -> Result<Option<Put>, Halt> {
    let (done, put) = put_from(ctx, api, tap, Source::Made(bytes))?;
    if len32(bytes.len()) == Some(done) { Ok(put) } else { Err(unsupported(api, WindowscodecsCase::CutStream).into()) }
}

/// 流れ `tap` の位置へ `source` を書き、位置を進める。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`、メモリの終わりを越えれば何も書かずに `MediumFull`、読むために開いたファイルは最後のエラーを 5 にして `AccessDenied`。番地を読めなければ access violation の答え
/// - 後: 書いた数。一部の流れは頼まれた大きさまでで、元の流れが足りなければ伸ばす @test(sake::guests wicstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 元の流れの位置を動かした後で止まる
fn put_from(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, source: Source<'_>) -> Result<(u32, Option<Put>), Halt> {
    let count = source.len()?;
    let number = match tap {
        Tap::Inner(number) => number,
        Tap::Outer(addr) => {
            let bytes = source.first(ctx, count)?;
            needs::write_outer(ctx, api, addr, &bytes)?;
            return Ok((count, None));
        }
        Tap::Guest(_) => return Err(unsupported(api, WindowscodecsCase::ForeignStream).into()),
    };
    match flow(ctx.dll(), number)? {
        Flow::New => Err(Refusal::NotInitialized.into()),
        Flow::Over(under) => {
            let under = self::tap(ctx, api, under)?;
            put_from(ctx, api, under, source)
        }
        Flow::Memory { start, size, at } => {
            let cursor = Cursor { at: placed(at, api)?, size };
            if count > cursor.left() {
                return Err(Refusal::MediumFull.into());
            }
            let bytes = source.first(ctx, count)?;
            write(ctx, Va::new(cursor.address(start)), &bytes)?;
            set_flow(ctx.dll_mut(), number, Flow::Memory { start, size, at: Spot::At(cursor.advanced(count)) })?;
            Ok((count, None))
        }
        Flow::Region { under, start, size, at } => {
            let at = placed(at, api)?;
            let len = within(count, Part { at, size, present: size }.left());
            if len == 0 {
                return Ok((0, None));
            }
            let outer = self::tap(ctx, api, under)?;
            let before = borrowed(ctx, api, outer, Stretch { start, size }.position(at))?;
            let (done, put) = put_from(ctx, api, outer, source.cut(len)?)?;
            placed_at(ctx, api, outer, before)?;
            set_flow(ctx.dll_mut(), number, Flow::Region { under, start, size, at: Spot::At(advanced(at, done)) })?;
            Ok((done, put))
        }
        Flow::File(_) => {
            ctx.set_last_error(WinError::ACCESS_DENIED)?;
            Err(Refusal::AccessDenied.into())
        }
        Flow::Out(at) => {
            let file = output(ctx.dll(), number)?;
            let bytes = source.first(ctx, count)?;
            set_flow(ctx.dll_mut(), number, Flow::Out(advanced(at, count)))?;
            Ok((count, (count != 0).then_some(Put { file, at, bytes })))
        }
    }
}
