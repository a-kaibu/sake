//! 読み終えた見出しからデコーダーを作る。

use super::*;

/// 読み終えた見出し。
#[derive(Clone, Debug, Save)]
pub(super) struct Head {
    /// 呼ばれたときの流れの位置。
    #[save(1)]
    pub(super) base: u64,
    /// 初めの画素の塊の位置。
    #[save(2)]
    pub(super) at: u64,
    /// その中身の長さ。
    #[save(3)]
    pub(super) len: u32,
    /// 画素の塊の名前で終わる、ファイルの頭。
    #[save(4)]
    pub(super) data: Vec<u8>,
    /// 流れの大きさ。
    #[save(5)]
    pub(super) size: u64,
}

/// 見出しを読み終えた後。読めるファイルなら、OnLoad は塊をたどってから、ほかはすぐデコーダーを書く。読めなければ流れを返して
/// 断る。
///
/// # 契約
/// - 拒む: 途中までの塊しか無いファイルと、読み方を測っていない作りは `UnmeasuredFile`
/// - 後: 次の呼び出しか、デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake::guests wiconload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
pub(super) fn finished(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut making: Making, opened: &Opened) -> Result<Reply, Halt> {
    let data = opened.file().ok_or(unsupported(API, WindowscodecsCase::UnmeasuredFile))?;
    match File::head_of_png(&data) {
        Ok(_) => {}
        Err(Unread::Fault(fault)) => return given_up(ctx, ticket, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    }
    let [a, b, c, d, ..] = opened.pixels;
    let head = Head { base: opened.base, at: opened.at, len: u32::from_be_bytes([a, b, c, d]), size: opened.size, data };
    if !making.on_load {
        return made(ctx, &making, head);
    }
    let color = opened.chunks.iter().find(|chunk| chunk.header.ends_with(b"iCCP"));
    let (walk, ask) = Walk::new(Within { base: opened.base, size: opened.size }, color);
    making.walking = Some(Walking { walk, head, reading: None });
    asked(ctx, ticket, making, ask)
}

/// BMP の見出しを読み終えた後。読めるファイルならデコーダーを書き、読めなければ流れを返して断る。
///
/// WICDecodeMetadataCacheOnLoad でも呼び順と次の名乗りの大きさは変わらない (実機で測った)。
///
/// # 契約
/// - 拒む: 読み方を測っていない作りは `UnmeasuredFile`
/// - 後: デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicstreambmp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
pub(super) fn bitmapped(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, making: Making, found: Bitmap) -> Result<Reply, Halt> {
    let file = match File::head_of_bmp(&found.bytes, found.size) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return given_up(ctx, ticket, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    };
    decoder::searched(ctx)?;
    let decoding = decoder::of_stream(ctx, making.stream, (found.base, None, None), Rc::from(found.bytes), file)?;
    hand_out(ctx, Object::Decoder(Box::new(decoding)), making.out)?;
    Ok(Reply::Return(S_OK))
}

/// GIF を最初の絵まで読み終えた後。画素は写すときに読む。
///
/// # 契約
/// - 拒む: OnLoad の呼び順と、読めない作りは `UnmeasuredFile`
/// - 後: デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicstreamgif::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
pub(super) fn animated(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, making: Making, base: u64, found: Found) -> Result<Reply, Halt> {
    if making.on_load {
        return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into());
    }
    let animation = Animation::new(found);
    let head = animation.outline();
    let file = match File::read(&head) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return given_up(ctx, ticket, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    };
    decoder::searched(ctx)?;
    loads::automation(ctx, Deed::ImagingGif)?;
    let mut decoding = decoder::of_stream(ctx, making.stream, (base, None, None), Rc::from(head), file)?;
    decoding.animation = Some(animation);
    hand_out(ctx, Object::Decoder(Box::new(decoding)), making.out)?;
    Ok(Reply::Return(S_OK))
}

/// JPEG の見出しを読み終えた後。OnLoad は塊の読み手の呼び順をたどってから、ほかはすぐデコーダーを書く。
///
/// # 契約
/// - 拒む: 読み順を測っていない塊の並びの OnLoad は `UnmeasuredFile`
/// - 後: 次の呼び出しか、[`pictured`] の答え @test(sake::guests wicstreamjpg::the_default_host_matches_windows) @test(sake::guests wicjpgload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
pub(super) fn photographed(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut making: Making, found: Jpeg) -> Result<Reply, Halt> {
    if !making.on_load {
        return pictured(ctx, ticket, making, found);
    }
    let (markers, ask) = Markers::new(&found).ok_or(unsupported(API, WindowscodecsCase::UnmeasuredFile))?;
    making.marking = Some(markers);
    asked(ctx, ticket, making, ask)
}

/// 塊の読み手の呼び出しの答えを受けた後。
///
/// # 契約
/// - 拒む: 読み順を測っていない答えは `UnmeasuredFile`
/// - 後: 次の呼び出しか、デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicjpgload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
pub(super) fn marked(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut making: Making, mut markers: Markers, answer: &Answer) -> Result<Reply, Halt> {
    let next = markers.step(answer);
    if markers.made_readers() {
        let sniffing = ctx.dll().sniffing.read();
        ctx.dll_mut().sniffing = sniffing;
    }
    match next {
        Marked::Ask(ask) => {
            making.marking = Some(markers);
            asked(ctx, ticket, making, ask)
        }
        Marked::Done => pictured(ctx, ticket, making, markers.found()),
        Marked::Failed(result) => given_up(ctx, ticket, making, result),
        Marked::Unmeasured => Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    }
}

/// JPEG のデコーダーを書く。読めなければ流れを返して断る。
///
/// # 契約
/// - 拒む: 読み方を測っていない作りは `UnmeasuredFile`
/// - 後: デコーダーを書いて S_OK か、流れを返してから断り @test(sake::guests wicstreamjpg::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
pub(super) fn pictured(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, making: Making, found: Jpeg) -> Result<Reply, Halt> {
    let file = match File::read(&found.bytes) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return given_up(ctx, ticket, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    };
    decoder::searched(ctx)?;
    let stream = Stream::new(found.bytes.clone(), found.size);
    let decoding = decoder::of_stream(ctx, making.stream, (found.base, None, Some(stream)), Rc::from(found.bytes), file)?;
    hand_out(ctx, Object::Decoder(Box::new(decoding)), making.out)?;
    Ok(Reply::Return(S_OK))
}

/// 流れを返してから `result` で断る。
///
/// # 契約
/// - 後: 始まりへ戻す呼び出し @test(sake::guests wiconload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 置き場を取った後で断る
pub(super) fn given_up(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut making: Making, result: u32) -> Result<Reply, Halt> {
    match making.opening.give_up(result) {
        Next::Ask(ask) => asked(ctx, ticket, making, ask),
        Next::Opened(_) | Next::Bitmap(_) | Next::Jpeg(_) | Next::Gif { .. } | Next::Refused(_) | Next::Accepted | Next::Unmeasured => Err(state("断りの呼び順").into()),
    }
}

/// 読み終えた見出しのデコーダーを出力先に書く。
///
/// # 契約
/// - 拒む: 出力先に書けなければ [`hand_out`] と同じ
/// - 後: 出力先に新しいデコーダーと S_OK @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake::guests wiconload::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
pub(super) fn made(ctx: &mut Ctx<'_, '_, Windowscodecs>, making: &Making, head: Head) -> Result<Reply, Halt> {
    let file = File::head_of_png(&head.data).map_err(|_| state("一度読めた PNG の見出し"))?;
    decoder::searched(ctx)?;
    let idat = copy::Idat::new(head.at, head.len, head.size);
    let decoding = decoder::of_stream(ctx, making.stream, (head.base, Some(idat), None), Rc::from(head.data), file)?;
    hand_out(ctx, Object::Decoder(Box::new(decoding)), making.out)?;
    Ok(Reply::Return(S_OK))
}
