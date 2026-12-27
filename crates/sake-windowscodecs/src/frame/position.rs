//! 流れの絵の読む位置。

use super::*;

/// `this` のデコーダーの状態。`this` はデコーダーか、その絵のポインタ。
///
/// # 契約
/// - 拒む: デコーダーの物でなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態を貸す @test(sake::guests wicreach::the_default_host_matches_windows)
pub(crate) fn held<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Decoding, End> {
    if let Object::Decoder(decoding) = object(ctx, api, this)? { Ok(decoding) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// ファイルの `start` から `end` までを流れから読み直す。
///
/// # 契約
/// - 拒む: 作ったときの中身と違えば `ChangedFile` で止まる
/// - 後: 流れの位置は `end` かファイルの終わり。読むと最後のエラーを変える流れなら変わる @test(sake::guests wicframe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u64, u64) -> Result<(), Halt>)]
pub(crate) fn again(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, start: u64, end: u64) -> Result<(), Halt> {
    let decoding = held(ctx, api, this)?;
    let (tap, base, data) = (decoding.tap, decoding.base, Rc::clone(&decoding.data));
    let within = |at: u64| match usize::try_from(at) {
        Ok(at) => at.min(data.len()),
        Err(core::num::TryFromIntError { .. }) => data.len(),
    };
    let known = data.get(within(start)..within(end)).absent_default(Absent::PastEnd);
    flow::placed_at(ctx, api, tap, Stretch { start: base, size: u64::MAX }.position(start))?;
    let bytes = flow::pull(ctx, api, tap, len32(known.len()).ok_or(state("流れから読み直す長さ"))?)?;
    if bytes == known { Ok(()) } else { Err(unsupported(api, WindowscodecsCase::ChangedFile).into()) }
}

/// 流れの位置を、このデコーダーだけが知る所にする。
///
/// # 契約
/// - 拒む: 流れが表に無ければ `End`
/// - 後: 位置は `reader` の読み終えた所 @test(sake::guests wicjpeg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32) -> Result<(), Halt>)]
pub(super) fn adrift(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, reader: u32) -> Result<(), Halt> {
    let tap = framed(ctx, api, this)?.0.tap;
    flow::cast_off(ctx, api, tap, reader)
}

/// 流れの位置が、前に読み終えた所のままであること。
///
/// # 契約
/// - 拒む: 動いていれば `ChangedFile` で止まる
/// - 後: 流れは読み終えた所に居る @test(sake::guests wicjpeg::the_default_host_matches_windows)
pub(super) fn unmoved(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(), Halt> {
    let decoding = held(ctx, api, this)?;
    let spot: Spot<u64> = flow::spot(ctx, api, decoding.tap)?;
    if spot == decoding.left { Ok(()) } else { Err(unsupported(api, WindowscodecsCase::ChangedFile).into()) }
}

/// 続きの塊を読んだか分からない写し: 読めば変わる最後のエラーが、変わっても同じであること。
///
/// # 契約
/// - 拒む: 読むと最後のエラーを変える流れで、最後のエラーが 0 でなければ `ReadCount` で止まる
/// - 後: 読んでも読まなくても最後のエラーは同じ @test(sake::guests wicjpeg::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 最後のエラーを読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(), Halt>)]
pub(super) fn perhaps(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(), Halt> {
    let tap = framed(ctx, api, this)?.0.tap;
    if flow::resets_error(ctx, api, tap)? && ctx.last_error()? != 0 { Err(unsupported(api, WindowscodecsCase::ReadCount).into()) } else { Ok(()) }
}

/// 前の続きを、どこまで読んだか分からないまま写した。絵の終わりまで写したなら、ファイルの中身を確かめる。
///
/// # 契約
/// - 拒む: 流れが動いているか中身が変わっていれば `ChangedFile`、最後のエラーが決まらなければ `ReadCount` で止まる
/// - 後: 位置は読み手だけが知る所 @test(sake::guests wicjpeg::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, bool) -> Result<(), Halt>)]
pub(super) fn went_on(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, all: bool) -> Result<(), Halt> {
    unmoved(ctx, api, this)?;
    perhaps(ctx, api, this)?;
    if all {
        again(ctx, api, this, 0, u64::MAX)?;
    }
    let reader = framed(ctx, api, this)?.0.reader;
    adrift(ctx, api, this, reader)
}
