//! 流れの位置と、読み手の後始末。

use super::*;

/// 流れ `tap` がそのまま重なる、ole32 の流れの今の位置。
///
/// # 契約
/// - 拒む: 底が ole32 の流れでなければ `None`
/// - 後: 底の流れの位置 @test(sake::guests wicstream::the_default_host_matches_windows)
pub(crate) fn outer_position(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<Option<u64>, End> {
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
pub(crate) fn unset(ctx: &Ctx<'_, '_, Windowscodecs>, number: u32) -> Result<(), Halt> {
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
pub(crate) fn stream_number(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<u32, End> {
    if let Object::Stream(number) = object(ctx, api, this)? { Ok(*number) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// 流れ `tap` の位置を読む。
///
/// # 契約
/// - 拒む: 初期化の前は `NotInitialized`
/// - 後: 位置。絵の読み手だけが知る所なら、その読み手 @test(sake::guests wicframe::the_default_host_matches_windows)
pub(crate) fn spot(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<Spot<u64>, Halt> {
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
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap, u32) -> Result<(), Halt>)]
pub(crate) fn cast_off(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap, reader: u32) -> Result<(), Halt> {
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
pub(crate) fn resets_error(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<bool, End> {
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
