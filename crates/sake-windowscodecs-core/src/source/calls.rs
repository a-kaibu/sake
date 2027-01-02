//! IWICBitmapSource の GetSize・GetPixelFormat・GetResolution。
//!
//! 全て Windows 実機 (guest/wicedge.golden・guest/wicconvert.golden・guest/wicguest.golden) で測った。ゲストの作った源の上の物は、初期化の
//! ときに決まったものは自分で答え、他は源の方法をそのまま呼ぶ。

use sake_image::{Container, Format, Size, Turn};
use sake_winapi::word::Word;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Halt, Step};

use crate::answering::{Stop, foreign, settled};
use crate::converting::Converter;
use crate::format::{DONT_CARE, guid_of};
use crate::guestly::method;
use crate::object::Object;
use crate::refusal::Refusal;
use crate::relay::Relayed;
use crate::source::{Facts, Objects, facts, shot};

#[cfg(test)]
mod tests;

/// GetSize の番号。
const GET_SIZE: u32 = 3;
/// GetPixelFormat の番号。
const GET_PIXEL_FORMAT: u32 = 4;
/// GetResolution の番号。
const GET_RESOLUTION: u32 = 5;

/// 絵の源の方法の借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a Objects,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの番地の幅。ゲストの物の表を読むのに使う。
    pub word: Word,
}

/// ゲストの作った源の上の物の答え方。
enum Outside {
    /// 大きさを自分で答える。
    Size(Size),
    /// 形式を自分で書く。
    Format(Format),
    /// 源の方法をそのまま呼ぶ。`checked` なら出力先の NULL を先に断る。
    Forward {
        /// 源。
        source: u32,
        /// 出力先の NULL を断る。
        checked: bool,
        /// 縦と横の出力先を入れ替える。
        swaps: bool,
    },
}

/// 方法。
#[derive(Clone, Copy)]
enum Asked {
    Size,
    Format,
    Resolution,
}

/// 出力先がどれも NULL でないこと。
fn given(outs: &[Va]) -> Result<(), Stop> {
    if outs.iter().any(|out| out.get() == 0) { Err(Refusal::InvalidArgument.into()) } else { Ok(()) }
}

impl State<'_> {
    /// `this` がゲストの作った源の上の物なら、方法 `asked` の答え方。
    fn outside(&self, this: u32, asked: Asked) -> Result<Option<Outside>, Halt> {
        let forward = |source, checked, swaps| Outside::Forward { source, checked, swaps };
        let shaped = |source: u32, size: Size, turn: Turn| match asked {
            Asked::Size => Outside::Size(size),
            Asked::Format => forward(source, true, false),
            Asked::Resolution => forward(source, true, turn.swaps()),
        };
        let outside = match self.objects.kind_ref(this).ok_or_else(foreign)? {
            Object::Converter(Converter::Ready(ready)) => {
                let Some(size) = ready.outside else { return Ok(None) };
                let same = ready.conversion.from() == ready.conversion.to();
                match asked {
                    Asked::Size => Outside::Size(size),
                    Asked::Format if same => forward(ready.source, false, false),
                    Asked::Format => Outside::Format(ready.conversion.to()),
                    Asked::Resolution => forward(ready.source, !same, false),
                }
            }
            Object::GuestClipper(clipper) => match asked {
                Asked::Size => Outside::Size(clipper.rect.size),
                Asked::Format | Asked::Resolution => forward(clipper.source, false, false),
            },
            Object::GuestTurner(turner) => match asked {
                Asked::Size => Outside::Size(turner.size),
                Asked::Format => forward(turner.source, false, false),
                Asked::Resolution => forward(turner.source, true, turner.turn.swaps()),
            },
            Object::GuestBitmap(lazy) => forward(lazy.source, false, false),
            Object::GuestDirect(direct) | Object::GuestDirectScaler(direct) => shaped(direct.source, direct.size, direct.turn),
            Object::GuestScaler(scaled) => match asked {
                Asked::Size => Outside::Size(scaled.scaler.size()),
                Asked::Format => Outside::Format(scaled.scaler.format()),
                Asked::Resolution => forward(scaled.source, false, false),
            },
            Object::Factory | Object::Palette(_) | Object::Bitmap(_) | Object::Lock(_) | Object::Converter(_) | Object::Clipper(_) | Object::Turner(_) | Object::Scaler(_) | Object::Stream(_) | Object::Decoder(_) | Object::Reader(_) | Object::Names(_) | Object::Info(_) | Object::ColorContext(_) | Object::Encoder(_) | Object::EncodeFrame(_) | Object::Options(_) => return Ok(None),
        };
        Ok(Some(outside))
    }

    /// 源の方法 `slot` を出力先 `outs` で呼ぶ頼み。
    fn forward(&mut self, source: u32, slot: u32, outs: &[Va]) -> Result<Step<Invoke, ()>, Halt> {
        let args = core::iter::once(source).chain(outs.iter().map(|out| out.get())).map(Argument::Value).collect();
        Ok(Step::Ask(method(&mut self.guest, (source, self.word), slot, args)?, ()))
    }

    /// 出力先へ幅と高さを書く。
    fn told_size(&mut self, size: Size, [width, height]: [Va; 2]) -> Result<(), Stop> {
        self.guest.write(width, &size.width.to_le_bytes())?;
        self.guest.write(height, &size.height.to_le_bytes())?;
        Ok(())
    }

    /// 出力先へ形式の GUID を書く。
    fn told_format(&mut self, out: Va, guid: [u8; 16]) -> Result<(), Stop> {
        Ok(self.guest.write(out, &guid)?)
    }

    /// `this` の源の大きさ・形式・解像度。
    fn facts(&self, this: u32) -> Result<Facts, Stop> {
        facts(self.objects, this).map_err(Stop::from)
    }
}

/// 自分で答えて終える。
fn done(result: Result<(), Stop>) -> Result<Step<Invoke, ()>, Halt> {
    Ok(Step::Done(settled(result)?))
}

/// IWICBitmapSource::GetSize。
pub struct GetSize;

impl Relayed for GetSize {
    type Args = (ComObject, Va, Va);
    type State<'a> = State<'a>;

    /// # 契約
    /// - 拒む: 絵の源でない物なら止まる。書けなければ access violation
    /// - 後: 出力先の NULL は E_INVALIDARG (JPEG の絵だけは何も書かずに S_OK)、初期化していない物はその失敗。他は幅と高さを書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicfactory::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::calls::tests::a_guest_bitmap_forwards_to_its_source)
    fn call(mut state: State<'_>, (this, width, height): Self::Args) -> Result<Step<Invoke, ()>, Halt> {
        let outs = [width, height];
        match state.outside(this.0, Asked::Size)? {
            Some(Outside::Size(size)) => return done(given(&outs).and_then(|()| state.told_size(size, outs))),
            Some(Outside::Forward { source, .. }) => return state.forward(source, GET_SIZE, &outs),
            Some(Outside::Format(_)) | None => {}
        }
        let jpeg = matches!(state.objects.kind_ref(this.0), Some(Object::Decoder(decoding)) if decoding.file.container == Container::Jpeg);
        if jpeg && outs.iter().any(|out| out.get() == 0) {
            return done(shot(state.objects, this.0).map(|_| ()).map_err(Stop::from));
        }
        done(given(&outs).and_then(|()| state.facts(this.0)).and_then(|facts| state.told_size(facts.size, outs)))
    }
}

/// IWICBitmapSource::GetPixelFormat。
pub struct GetPixelFormat;

impl Relayed for GetPixelFormat {
    type Args = (ComObject, Va);
    type State<'a> = State<'a>;

    /// # 契約
    /// - 拒む: 絵の源でない物なら止まる。書けなければ access violation
    /// - 後: 出力先の NULL は E_INVALIDARG、初期化していない物はその失敗 (大きさの変換だけは GUID_WICPixelFormatDontCare か、補間を断ったときの形式で S_OK)。他は形式の GUID を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::calls::tests::a_guest_bitmap_forwards_to_its_source)
    fn call(mut state: State<'_>, (this, out): Self::Args) -> Result<Step<Invoke, ()>, Halt> {
        match state.outside(this.0, Asked::Format)? {
            Some(Outside::Format(format)) => return done(given(&[out]).and_then(|()| state.told_format(out, guid_of(format)))),
            Some(Outside::Forward { source, checked, .. }) => {
                if checked && out.get() == 0 {
                    return done(Err(Refusal::InvalidArgument.into()));
                }
                return state.forward(source, GET_PIXEL_FORMAT, &[out]);
            }
            Some(Outside::Size(_)) | None => {}
        }
        if let (true, Some(Object::Scaler(scaling))) = (out.get() != 0, state.objects.kind_ref(this.0)) {
            let guid = match scaling.format() {
                Some(format) => guid_of(format),
                None => DONT_CARE,
            };
            return done(state.told_format(out, guid));
        }
        done(given(&[out]).and_then(|()| state.facts(this.0)).and_then(|facts| state.told_format(out, guid_of(facts.format))))
    }
}

/// 二つの語の double のバイト (小さい桁の語から)。
const fn double(low: u32, high: u32) -> [u8; 8] {
    let ([a, b, c, d], [e, f, g, h]) = (low.to_le_bytes(), high.to_le_bytes());
    [a, b, c, d, e, f, g, h]
}

/// IWICBitmapSource::GetResolution。
pub struct GetResolution;

impl Relayed for GetResolution {
    type Args = (ComObject, Va, Va);
    type State<'a> = State<'a>;

    /// # 契約
    /// - 拒む: 絵の源でない物なら止まる。書けなければ access violation
    /// - 後: 出力先の NULL は E_INVALIDARG、初期化していない物はその失敗。他は横と縦の解像度 (double) を書いて S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::calls::tests::a_guest_bitmap_forwards_to_its_source)
    fn call(mut state: State<'_>, (this, across, down): Self::Args) -> Result<Step<Invoke, ()>, Halt> {
        if let Some(Outside::Forward { source, checked, swaps }) = state.outside(this.0, Asked::Resolution)? {
            if checked && (across.get() == 0 || down.get() == 0) {
                return done(Err(Refusal::InvalidArgument.into()));
            }
            let outs = if swaps { [down, across] } else { [across, down] };
            return state.forward(source, GET_RESOLUTION, &outs);
        }
        done(given(&[across, down]).and_then(|()| state.facts(this.0)).and_then(|facts| {
            let [x0, x1, y0, y1] = facts.resolution;
            state.guest.write(across, &double(x0, x1))?;
            state.guest.write(down, &double(y0, y1))?;
            Ok(())
        }))
    }
}
