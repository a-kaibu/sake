//! インクの値の源と、色の採り方。

use super::*;

/// 頼まれた変換が、源の色からパレットを選ぶか (パレットを渡さず、種類が中央値分割の、索引の形式への変換)。
///
/// # 契約
/// - 後: 選ぶなら真 @test(sake::guests wicguestcut::the_default_host_matches_windows)
pub(super) const fn sampling(init: Init, to: Format) -> bool {
    matches!(to, Format::Index(_)) && init.asked.kind == 1 && init.asked.palette == 0
}

/// 源の色を読み始める。読み方は IWICPalette::InitializeFromBitmap と同じで、CMYK の源は聞き終えた所から読む。
///
/// # 契約
/// - 拒む: パレットの物を作れないか、源の表を読めなければ止まる
/// - 後: 色を読む始めの呼び出し @test(sake::guests wicguestcut::the_default_host_matches_windows)
pub(super) fn sample_colors(ctx: &mut Ctx<'_, '_, Windowscodecs>, resume: Resume) -> Result<Reply, Halt> {
    let Format::Index(depth) = resume.to else { return Err(state("パレットを選ぶ変換の形式").into()) };
    let chosen = made(ctx, Object::Palette(Palette::default()))?;
    let resume = Resume { init: Init { chosen, ..resume.init }, ..resume };
    let start = sample::Start { this: chosen, source: resume.init.source, count: u32::try_from(words::entries(depth)).map_err(|_| Refusal::ValueOverflow)?, transparent: resume.clear, converting: Some(resume) };
    if resume.first == Format::Cmyk32 { sample::inked_from(ctx, start, resume.size) } else { sample::start(ctx, start) }
}

/// 源の色を読み終えた (`code` はその答え) 後の、初期化の続き。
///
/// # 契約
/// - 拒む: 読みの失敗はその答えで、変換器は使えなくなる
/// - 後: 次の呼び出し @test(sake::guests wicguestcut::the_default_host_matches_windows)
pub(crate) fn colors_read(ctx: &mut Ctx<'_, '_, Windowscodecs>, resume: Resume, code: u32) -> Result<Reply, Halt> {
    let Resume { init, first, to, .. } = resume;
    if first != Format::Cmyk32 {
        return if failed(code) { broken(ctx, init, code) } else { converting_from(ctx, init, first, to) };
    }
    if failed(code) { broken_inked(ctx, init, code) } else { inked_ready(ctx, resume) }
}

/// 変換の元のインターフェイスを尋ねる。
///
/// # 契約
/// - 拒む: 源の表を読めなければ access violation
/// - 後: QueryInterface の呼び出し @test(sake::guests wicguestconv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表を読むために借りる
pub(super) fn converting_from(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, first: Format, to: Format) -> Result<Reply, Halt> {
    queried(ctx, init.source, IID_CONVERTING, super::super::Step::Convert(Step::Bitmap(init, first, to)))
}

/// CMYK の源の準備を終えた後で、ディザと種類を確かめて変換器を作る。
///
/// # 契約
/// - 拒む: 範囲の外のディザかパレットの種類は `InvalidArgument` で、変換器は使えなくなる
/// - 後: 源の参照を三つ持つ変換器と S_OK @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`finished`] の通り
pub(super) fn inked_ready(ctx: &mut Ctx<'_, '_, Windowscodecs>, resume: Resume) -> Result<Reply, Halt> {
    let Resume { init, size, first, to, clear: _ } = resume;
    match converter::dithered(ctx, first, to, init.asked) {
        Ok(_) => finished(ctx, init, size, (first, to), None),
        Err(Halt::Answer(Reply::Return(code))) => broken_inked(ctx, init, code),
        Err(halt) => Err(halt),
    }
}

/// CMYK の源の準備の後で断る。
///
/// # 契約
/// - 後: 源の参照を三つ持ち、`code` を返す @test(sake::guests wicguestcut::the_default_host_matches_windows)
/// - 失敗: [`kept`] の通り
pub(super) fn broken_inked(ctx: &mut Ctx<'_, '_, Windowscodecs>, init: Init, code: u32) -> Result<Reply, Halt> {
    dropped(ctx, init.chosen)?;
    kept(ctx, init.this, Converter::BrokenInked(init.source), (init.source, 3), code)
}
