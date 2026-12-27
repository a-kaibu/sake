//! 変換した画素の受け渡し。

use super::*;

/// 変換器 `this` の矩形の画素を、源から読んで変える。
///
/// # 契約
/// - 拒む: 源の拒み
/// - 後: 変えた画素。値をそのまま写す変換なら、行の端のビットも源のまま。誤差を散らす変換は源を一行ずつ読み、続きでない行からなら、始めの行から矩形の幅でたどり直す @test(sake::guests wicspread::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicgrays::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 源を読む途中で止まる。それまでの行の誤差は残る
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect) -> Result<Rows, Halt>)]
pub(crate) fn converted(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect) -> Result<Rows, Halt> {
    let taken = ready(ctx, api, this)?;
    let (source, conversion) = (taken.source, Rc::clone(&taken.conversion));
    if conversion.copies() {
        return source::rows(ctx, api, source, rect);
    }
    let Rect { x, y, size: Size { width, height } } = rect;
    let (read, write) = (source::row_len(conversion.from(), width)?, source::row_len(conversion.to(), width)?);
    let mut bytes = Vec::new();
    if !conversion.carries() {
        let under = source::rows(ctx, api, source, rect)?;
        let mut errors = Errors::default();
        for (row, down) in under.bytes.chunks(read.max(1)).zip(y..) {
            let start = bytes.len();
            bytes.extend(std::iter::repeat_n(0, write));
            if let Some(target) = bytes.get_mut(start..) {
                conversion.row(&mut errors, sake_image::Run { x, y: down, width }, row, target);
            }
        }
        return Ok(Rows { bytes, whole: false });
    }
    let lead = conversion.lead(&ready(ctx, api, this)?.errors, y).absent(Absent::NotFound, y);
    for down in lead..lines(Rect { x, y, size: Size { width, height } }).end {
        let left = if down < y { 0 } else { x };
        let under = source::rows(ctx, api, source, Rect { x: left, y: down, size: Size { width, height: 1 } })?;
        let start = bytes.len();
        if down >= y {
            bytes.extend(std::iter::repeat_n(0, write));
        }
        let target = bytes.get_mut(start..).absent_default(Absent::PastEnd);
        conversion.row(&mut ready(ctx, api, this)?.errors, sake_image::Run { x: left, y: down, width }, &under.bytes, target);
    }
    Ok(Rows { bytes, whole: false })
}

/// 初期化した変換器 `this` を書き換えるために借りる。
///
/// # 契約
/// - 拒む: 初期化した変換器でなければ `End`
/// - 後: 中身を貸す @test(sake::guests wicspread::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書き換えるために借りる。中身は変えない
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<&mut Ready, Halt>)]
pub(super) fn ready<'a>(ctx: &'a mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'a mut Ready, Halt> {
    let Object::Converter(Converter::Ready(ready)) = object_mut(ctx, api, this)? else { return Err(state("画素の形式の変換器").into()) };
    Ok(ready)
}

/// IWICFormatConverter::CanConvert。
///
/// # 契約
/// - 拒む: 変換器でない物なら `End`。形式を読めないか書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は、二つとも知っている形式なら 1、そうでなければ 0 を書いて S_OK (初期化の前でもよい) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn can_convert(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, from, to, out): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWICFormatConverter::CanConvert";
    object(ctx, API, this.0)?;
    settled(given(out).and_then(|()| {
        let (from, to) = (known_at(ctx, API, from)?, known_at(ctx, API, to)?);
        let known = from.is_some() && to.is_some();
        looked_up(ctx, if known { Listed::Converters } else { Listed::Everything })?;
        if known && from != to && (from == Some(Format::Cmyk32) || to == Some(Format::Cmyk32)) {
            loads::ink_asked(ctx)?;
        }
        write(ctx, out, &u32::from(known).to_le_bytes())
    }))
}
