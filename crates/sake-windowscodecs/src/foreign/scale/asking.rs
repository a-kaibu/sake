//! 源へ尋ねた答えを受ける。

use super::*;

/// 初期化の問いの答え。
///
/// # 契約
/// - 拒む: 源の答えの失敗と初期化の拒みは HRESULT
/// - 後: 次の呼び出しか S_OK @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を書き換えた後で止まる
pub(super) fn asking(ctx: &mut Ctx<'_, '_, Windowscodecs>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, Halt> {
    match step {
        Step::Fitted(start) => {
            initializable(ctx, start)?;
            if start.closest == Some(start.target) {
                return queried(ctx, start.source, IID_PLANAR, super::super::Step::Scale(Step::Shrunk(start)));
            }
            formatted(ctx, start.source, Step::Second(start))
        }
        Step::Shrunk(start) => {
            alone(API, result)?;
            fitted(ctx, start)
        }
        Step::First(start) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            queried(ctx, start.source, IID_CONVERTING, super::super::Step::Scale(Step::Converting(start)))
        }
        Step::Converting(start) => {
            alone(API, result)?;
            called(ctx, start.source, ADD_REF, Step::Held(Start { held: true, ..start }))
        }
        Step::Held(start) => {
            initializable(ctx, start)?;
            formatted(ctx, start.source, Step::Second(start))
        }
        Step::Second(start) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            scaled(format_in(API, contents)?.bits(), start.target)?;
            formatted(ctx, start.source, Step::Third(start))
        }
        Step::Third(start) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            let format = format_in(API, contents)?;
            if let Err(refused) = interpolation(start.mode) {
                let answered = answering(start.mode, format)?;
                *object_mut(ctx, API, start.this)? = Object::Scaler(State::Refused(answered));
                return Err(refused.into());
            }
            let known = Known { start, format };
            match start.closest {
                Some(size) => sizing(ctx, Measured { known, size, palette: 0 }),
                None => sized(ctx, start.source, super::super::Step::Scale(Step::Size(known))),
            }
        }
        Step::Size(known) => {
            if failed(result) {
                // 初めの大きさで断られた物は、索引の形式でなければ、知らない補間を断ったときと同じく形式だけは答える。
                if !matches!(known.format, Format::Index(_)) {
                    let answered = answering(known.start.mode, known.format)?;
                    *object_mut(ctx, API, known.start.this)? = Object::Scaler(State::Refused(answered));
                }
                return Err(Halt::Answer(Reply::Return(result)));
            }
            sizing(ctx, Measured { known, size: size_in(contents)?, palette: 0 })
        }
        Step::Again(measured) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            if measured.known.start.closest.is_some() {
                return colored(ctx, measured);
            }
            sized(ctx, measured.known.start.source, super::super::Step::Scale(Step::Resized(measured)))
        }
        Step::Resized(measured) => {
            if failed(result) {
                return Err(Halt::Answer(Reply::Return(result)));
            }
            colored(ctx, measured)
        }
        Step::Palette(measured) => {
            if failed(result) {
                dropped(ctx, measured.palette)?;
                return Err(Halt::Answer(Reply::Return(result)));
            }
            planar(ctx, measured)
        }
        Step::Planar(measured) => {
            alone(API, result)?;
            ready(ctx, measured)
        }
        Step::Transform(_) | Step::Found(_) | Step::Attached(_) | Step::Closest(_) | Step::Leaving(_) | Step::Left(_) | Step::Read(_) | Step::Line(_) => Err(state("大きさの変換の初期化の段").into()),
    }
}

/// 初期化できる引数と物か。
///
/// # 契約
/// - 拒む: 0 の大きさは E_INVALIDARG、初期化した物は WINCODEC_ERR_WRONGSTATE
/// - 後: 何も変えない @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(super) fn initializable(ctx: &Ctx<'_, '_, Windowscodecs>, start: Start) -> Result<(), Halt> {
    if start.target.width == 0 || start.target.height == 0 {
        return Err(Refusal::InvalidArgument.into());
    }
    if matches!(object(ctx, API, start.this)?, Object::GuestScaler(_) | Object::GuestDirectScaler(_) | Object::Scaler(State::Ready(_))) {
        return Err(Refusal::WrongState.into());
    }
    Ok(())
}

/// 写しのインターフェイスが頼まれた大きさを答えた: そのまま写す物になる。
///
/// # 契約
/// - 拒む: スレッドが無ければ `End`
/// - 後: 尋ねて受けた参照を返して S_OK。源と写しのインターフェイスの参照は物が持つ @test(sake::guests wicshrunk::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を書き換えた後で止まる
pub(super) fn fitted(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: Start) -> Result<Reply, Halt> {
    let direct = Direct::fitted(start.source, start.transform, start.target);
    *object_mut(ctx, API, start.this)? = Object::GuestDirectScaler(direct);
    Ok(series::methods(ctx, vec![Method::release(start.transform)], S_OK)?)
}

/// 源の大きさが分かった後の問い。
///
/// # 契約
/// - 拒む: 表を読めなければ access violation
/// - 後: GetPixelFormat か QueryInterface の呼び出し @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn sizing(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    if native(measured.known.format) {
        return planar(ctx, measured);
    }
    formatted(ctx, measured.known.start.source, Step::Again(measured))
}

/// 索引の形式ならパレットを聞き、そうでなければ Q を尋ねる。
///
/// # 契約
/// - 拒む: 物を作れないか、表を読めなければ止まる
/// - 後: CopyPalette か QueryInterface の呼び出し @test(sake::guests wicshrunk::the_default_host_matches_windows) @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(super) fn colored(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    if !matches!(measured.known.format, Format::Index(_)) {
        return planar(ctx, measured);
    }
    let palette = made(ctx, Object::Palette(Palette::default()))?;
    let step = Step::Palette(Measured { palette, ..measured });
    asked(ctx, measured.known.start.source, COPY_PALETTE, vec![Arg::Value(palette)], super::super::Step::Scale(step))
}

/// 補間の語 `mode` で形式 `format` を変換するときの答える形式。知らない補間は最近傍と数える。
///
/// # 契約
/// - 拒む: 扱わない変換は `FloatScaler` で止まる
/// - 後: 答える形式 @test(sake::guests wicguestscale::the_default_host_matches_windows)
pub(super) fn answering(mode: u32, format: Format) -> Result<Format, Halt> {
    let mode = match interpolation(mode) {
        Ok(mode) => mode,
        // 受けない補間は、初期化が断る。
        Err(Refusal::InvalidArgument) => Interpolation::Nearest,
        Err(refusal) => return Err(refusal.into()),
    };
    Scaler::answering(mode, format).map_err(|refused| scaler_case(API, refused))
}

/// 聞き終えたもので大きさの変換を作り、源の参照を持つ。
///
/// # 契約
/// - 拒む: パレットの色が無ければ `PaletteUnavailable`、扱わない変換は `FloatScaler`・`HugeScaler` で止まる
/// - 後: 大きさの変換は初期化し、尋ねて受けた写しのインターフェイスを返して S_OK @test(sake::guests wicguestscale::the_default_host_matches_windows) @test(sake::guests wicshrunk::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を書き換えた後で止まる
pub(super) fn ready(ctx: &mut Ctx<'_, '_, Windowscodecs>, measured: Measured) -> Result<Reply, Halt> {
    let Measured { known: Known { start, format }, size, palette } = measured;
    let colors = if palette == 0 { None } else { Some(palette_at(ctx, API, palette)?) };
    dropped(ctx, palette)?;
    if colors.as_ref().is_some_and(|colors| colors.colors().is_empty()) {
        return Err(Refusal::PaletteUnavailable.into());
    }
    let mode = interpolation(start.mode)?;
    let scaler = Scaler::new(mode, format, colors.as_ref(), size, start.target).map_err(|refused: ScaleRefused| scaler_case(API, refused))?;
    if format == Format::Cmyk32 {
        inked(ctx)?;
    }
    let transform = if start.closest.is_some() { start.transform } else { 0 };
    *object_mut(ctx, API, start.this)? = Object::GuestScaler(Scaled { source: start.source, scaler: Rc::new(scaler), held: Held::default(), broken: false, transform });
    let mut methods = Vec::new();
    if start.transform != 0 {
        methods.push(Method::release(start.transform));
    }
    if !start.held {
        methods.push(Method::add_ref(start.source));
    }
    Ok(series::methods(ctx, methods, S_OK)?)
}
