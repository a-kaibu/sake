//! 流れとファイルからデコーダーを作る。

use sake_winapi::portable::WordOut;
use super::*;
use sake_windowscodecs_core::decoder::idat::Idat;
use sake_windowscodecs_core::decoder::state::Scanned;

/// デコーダーを探した。初めてで、部品の表を全ては読んでいなければ、最後のエラーは 0。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 探した跡が残る @test(sake::guests wicdecoder::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>) -> Result<(), End>)]
pub(crate) fn searched(ctx: &mut Ctx<'_, '_, Windowscodecs>) -> Result<(), End> {
    if !ctx.dll().sought.any && ctx.dll().listed != Listed::Everything {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    ctx.dll_mut().sought.any = true;
    Ok(())
}

/// ゲームの流れ `stream` の位置 `base` から読み終えた見出し `data` のデコーダー。流れの参照は持っているものとする。
///
/// # 契約
/// - 拒む: 読み手の番号が尽きれば `Limit`
/// - 後: 画素を持たないデコーダー @test(sake::guests wicincoming::the_default_host_matches_windows)
pub(crate) fn of_stream(ctx: &mut Ctx<'_, '_, Windowscodecs>, stream: u32, (base, idat, scan): (u64, Option<Idat>, Option<Stream>), data: Rc<[u8]>, file: File) -> Result<Decoding, End> {
    let reader = ctx.dll().next_reader;
    ctx.dll_mut().next_reader = reader.checked_add(1).ok_or(End::Limit(kome::Resource::Objects))?;
    Ok(Decoding { tap: Tap::Guest(stream), base, data, file: Rc::new(file), left: Spot::At(0), reader, copied: BTreeMap::new(), roomy: false, shrunk: Vec::new(), profiled: false, asked: BTreeMap::new(), handled: false, scanned: Scanned::Upto(1), idat, scan, animation: None })
}

/// 流れ `tap` の今の位置から始まるファイルのデコーダーを作る。流れの参照は増やさない。
///
/// # 契約
/// - 拒む: 初期化の前の流れは `NotInitialized`、ほかは [`parsed`] と同じで、流れの位置は元に戻る
/// - 後: デコーダーの状態。流れの位置は見出しを読み終えた所 @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicheld::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, Tap) -> Result<Decoding, Halt>)]
pub(super) fn opened(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, tap: Tap) -> Result<Decoding, Halt> {
    let base = flow::spot(ctx, api, tap)?.known().ok_or(unsupported(api, WindowscodecsCase::AdriftStream))?;
    let whole = flow::extent(ctx, api, tap)?.0;
    let left = Part { at: base, size: whole, present: whole }.left();
    let data = flow::pull(ctx, api, tap, u32::try_from(left).map_err(|_| End::Limit(kome::Resource::HostMemory))?)?;
    flow::placed_at(ctx, api, tap, base)?;
    let file = parsed(api, base, &data);
    searched(ctx)?;
    // GIF の読み手は、読めないファイルでも名乗りで選ばれて動く。
    if data.starts_with(b"GIF8") {
        loads::automation(ctx, Deed::ImagingGif)?;
    }
    // 探し終えた後にも流れを読むので、読むと最後のエラーを変える流れなら変わる。
    flow::pull(ctx, api, tap, 1)?;
    flow::placed_at(ctx, api, tap, base)?;
    let file = file?;
    let reader = ctx.dll().next_reader;
    ctx.dll_mut().next_reader = reader.checked_add(1).ok_or(End::Limit(kome::Resource::Objects))?;
    match file.rest {
        Some(rest) => flow::placed_at(ctx, api, tap, Stretch { start: base, size: u64::MAX }.position(rest))?,
        None => flow::cast_off(ctx, api, tap, reader)?,
    }
    let left = flow::spot(ctx, api, tap)?;
    Ok(Decoding { tap, base, data: Rc::from(data), file: Rc::new(file), left, reader, copied: BTreeMap::new(), roomy: false, shrunk: Vec::new(), profiled: false, asked: BTreeMap::new(), handled: false, scanned: Scanned::Upto(1), idat: None, scan: None, animation: None })
}

/// IWICImagingFactory::CreateDecoderFromStream の中身。`on_load` は WICDecodeMetadataCacheOnLoad。
///
/// # 契約
/// - 前: 流れと出力先は NULL でない @caller
/// - 拒む: [`opened`] と同じ
/// - 後: 出力先に、流れの参照を一つ持つ新しいデコーダー。ゲームの流れは方法を呼ぶ @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicheld::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, WordOut, bool) -> Result<Reply, Halt>)]
pub(crate) fn from_stream(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, stream: u32, out: WordOut, on_load: bool) -> Result<Reply, Halt> {
    if ctx.dll().objects.kind_ref(stream).is_none() && !needs::is_outer(ctx, stream) {
        return incoming::begin(ctx, stream, out, on_load);
    }
    let tap = flow::tap(ctx, api, stream)?;
    let decoding = opened(ctx, api, tap)?;
    if on_load {
        loaded(ctx, &decoding);
    }
    flow::keep(ctx, api, tap)?;
    super::super::objects::hand_out(ctx, Object::Decoder(Box::new(decoding)), out)?;
    Ok(Reply::Return(S_OK))
}

/// WICDecodeMetadataCacheOnLoad で読んだ後の、次の名乗りの大きさ。
///
/// # 契約
/// - 後: [`sake_windowscodecs_core::incoming::sniffing::Sniffing::loaded`] の答え @test(sake::guests wicincoming::the_default_host_matches_windows)
pub(super) fn loaded(ctx: &mut Ctx<'_, '_, Windowscodecs>, decoding: &Decoding) {
    let sniffing = ctx.dll().sniffing.loaded(&decoding.data);
    ctx.dll_mut().sniffing = sniffing;
}

/// 読み終えたファイルの流れ `number` のデコーダーを作り、出力先へ書く。流れの参照はデコーダーへ渡し、作れなければ返す。
///
/// # 契約
/// - 拒む: 書けない出力先は `UnwritableOut` で止まる
/// - 後: 答えの HRESULT。断るときはファイルを閉じ、出力先は触らない @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, WordOut, bool) -> Result<u32, End>)]
pub(crate) fn from_file(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, number: u32, out: WordOut, on_load: bool) -> Result<u32, End> {
    let tap = Tap::Inner(number);
    match opened(ctx, api, tap) {
        Ok(decoding) => {
            if on_load {
                loaded(ctx, &decoding);
            }
            let addr = made(ctx, Object::Decoder(Box::new(decoding)))?;
            match write(ctx, out.at(), &out.width().address(addr)) {
                Ok(()) => Ok(S_OK),
                Err(Halt::Answer(_)) => Err(unsupported(api, WindowscodecsCase::UnwritableOut)),
                Err(Halt::End(end)) => Err(end),
            }
        }
        Err(Halt::Answer(Reply::Return(code))) => {
            flow::loosen(ctx, api, tap)?;
            Ok(code)
        }
        Err(Halt::Answer(_)) => Err(state("ファイルの流れを読めない")),
        Err(Halt::End(end)) => Err(end),
    }
}

/// 読み終えたファイルの、参照が一つの新しい流れ。
///
/// # 契約
/// - 拒む: 流れの番号が尽きれば `Limit`
/// - 後: 先頭に居るファイルの流れの番号 @test(sake::guests wicdecoder::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Windowscodecs, flow::Held) -> Result<u32, End>)]
pub(crate) fn file_flow(dll: &mut Windowscodecs, held: flow::Held) -> Result<u32, End> {
    let number = flow::opened_flow(dll, Flow::File(Spot::At(0)))?;
    dll.held.insert(number, held);
    Ok(number)
}

/// デコーダーを消した後の片付け: 流れと置き場を返す。
///
/// # 契約
/// - 拒む: 流れが表に無ければ `End`
/// - 後: 流れの参照が一つ減る。ほかの物の参照を減らすなら、その番地 @test(sake::guests wicheld::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, &Decoding) -> Result<Option<u32>, End>)]
pub(crate) fn discard(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, decoding: &Decoding) -> Result<Option<u32>, End> {
    if decoding.roomy {
        ctx.dll_mut().rooms.give();
    }
    flow::loosen(ctx, api, decoding.tap)
}
