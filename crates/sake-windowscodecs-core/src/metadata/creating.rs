//! メタデータの読み手と、名前の並びを作る方法。

use std::rc::Rc;

use sake_image::{Container, GifPart, Label, Meta, Place};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeSet;
use sake_save::Save;
use sake_core::end::Broken;
use sake_winapi::portable::WordOut;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::guestly::pointed;
use crate::answering::{Stop, foreign, given, settled};
use crate::cases::WindowscodecsCase;
use crate::decoder::state::{Decoding, Tap};
use crate::incoming::gif::animation::Animation;
use crate::incoming::gif::{IMAGE, Listed};
use crate::incoming::sniffing::Sniffing;
use crate::metadata::state::{Asked, Listing, MetaReader, Source};
use crate::object::calls::NewWicObject;
use crate::object::{Face, Object};
use crate::refusal::Refusal;
use crate::source::{Objects, framed};

#[cfg(test)]
mod tests;

/// 作る方法の借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a mut Objects,
    /// 次にゲームの流れから作るデコーダーの名乗りの大きさ。
    pub sniffing: &'a mut Sniffing,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 物を作った後の続き: ポインタの出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Handed(WordOut);

/// 作る方法の一手。
type Making = Step<NewWicObject, Handed>;

/// 作った物のポインタを出力先へ書いて S_OK。
fn handed(mut state: State<'_>, Handed(out): Handed, address: u32) -> Result<Making, Halt> {
    pointed(&mut state.guest, out, address)?;
    Ok(Step::Done(Answer::new(0)))
}

/// 始めの一手の結果を方法の答えにする。
fn started(made: Result<(Object, WordOut), Stop>) -> Result<Making, Halt> {
    match made {
        Ok((object, out)) => Ok(Step::Ask(NewWicObject(object), Handed(out))),
        Err(stop) => Ok(Step::Done(settled(Err(stop))?)),
    }
}

/// ゲームの流れの GIF の、作成で読んだ中身からの塊。流れから中身を読んでいない作り (OnDemand) と、ほかの入れ物は `ForeignStream`。
///
/// # 契約
/// - 拒む: OnLoad で終わりまで読んだ GIF でなければ `ForeignStream` で止まる @test(sake_windowscodecs_core::metadata::creating::tests::only_loaded_streams_have_a_reader)
/// - 後: 画面の見出しと読んだ区画からの塊 @test(sake::guests wicgifmeta::the_default_host_matches_windows)
pub(super) fn streamed(decoding: &Decoding, picture: Option<u32>) -> Result<Meta, Stop> {
    let refused = || Stop::Halted(Halt::Refused(WindowscodecsCase::ForeignStream.into()));
    let listed = decoding.animation.as_ref().and_then(Animation::parts).ok_or_else(refused)?;
    let head = decoding.data.first_chunk::<13>().ok_or(Stop::Halted(Halt::Broken(Broken::State("GIF の画面の見出し"))))?;
    let parts = (0_u32..).zip(listed).map(|(index, part)| match part {
        Listed::Control(control) => GifPart::Control(*control),
        Listed::Extension { label, raw } => {
            let body = raw.get(2..raw.len().saturating_sub(1)).absent(Absent::PastEnd, &[]);
            GifPart::Extension { label: *label, raw, body }
        }
        Listed::Shot(head) => GifPart::Shot(*head),
        Listed::Pending { label: 0xfe, .. } => GifPart::Pending { label: Label::Comment, index },
        Listed::Pending { label: 0xff, .. } => GifPart::Pending { label: Label::Application, index },
        Listed::Pending { label: IMAGE, .. } => GifPart::Pending { label: Label::Image, index },
        Listed::Unread | Listed::Pending { .. } => GifPart::Unread,
    });
    Ok(Meta::gif(*head, parts, picture))
}

impl State<'_> {
    /// `this` のデコーダー。
    fn decoding(&self, this: ComObject) -> Result<&Decoding, Halt> {
        match (self.objects.face_at(this.0), self.objects.kind_ref(this.0)) {
            (Some(Face::Decoder), Some(Object::Decoder(decoding))) => Ok(decoding),
            _ => Err(foreign()),
        }
    }

    /// デコーダーか絵 `owner` の `picture` の新しい読み手と、その参照。
    fn reader(&mut self, owner: u32, picture: Option<u32>) -> Result<Object, Stop> {
        let Some(Object::Decoder(decoding)) = self.objects.kind_mut(owner) else { return Err(Stop::Halted(foreign())) };
        let meta = if let Some(asked) = decoding.asked.get(&picture) {
            Rc::clone(&asked.meta)
        } else {
            let read = match decoding.tap {
                Tap::Guest(_) => streamed(decoding, picture)?,
                Tap::Inner(_) | Tap::Outer(_) => Meta::read(&decoding.data, decoding.file.container, picture).ok_or(Refusal::UnsupportedOperation)?,
            };
            let meta = Rc::new(read);
            decoding.asked.insert(picture, Asked { meta: Rc::clone(&meta), opened: BTreeSet::new(), reached: 0, sought: false });
            meta
        };
        self.objects.add_ref(owner, foreign())?;
        // GIF は読み手を作るだけで塊の読み手を作る。
        if meta.container == Container::Gif {
            *self.sniffing = self.sniffing.read();
        }
        Ok(Object::Reader(MetaReader { source: Source { owner, picture, meta, place: Place::Whole }, path: Vec::new() }))
    }
}

/// IWICMetadataQueryReader::GetEnumerator。
pub struct GetEnumerator;

impl Operation for GetEnumerator {
    type Args = (ComObject, WordOut);
    type State<'a> = State<'a>;
    type Ask = NewWicObject;
    type Next = Handed;

    /// # 契約
    /// - 拒む: 読み手でなければ `NotWicObject` で止まる。書けなければ access violation
    /// - 後: 出力先の NULL は E_INVALIDARG。他は読み手の出どころの参照を一つ増やし、初めから並べる列挙を作って書き S_OK @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::creating::tests::an_enumerator_holds_the_owner)
    fn start(state: State<'_>, (this, out): Self::Args) -> Result<Making, Halt> {
        let Some(Object::Reader(reader)) = state.objects.kind_ref(this.0) else { return Err(foreign()) };
        let source = reader.source.clone();
        started((|| {
            given(out.at().get())?;
            state.objects.add_ref(source.owner, foreign())?;
            Ok((Object::Names(Listing { source, at: 0, copied: false }), out))
        })())
    }

    fn resume(state: State<'_>, next: Handed, address: u32) -> Result<Making, Halt> {
        handed(state, next, address)
    }
}

/// IWICBitmapDecoder::GetMetadataQueryReader。
pub struct DecoderReader;

impl Operation for DecoderReader {
    type Args = (ComObject, WordOut);
    type State<'a> = State<'a>;
    type Ask = NewWicObject;
    type Next = Handed;

    /// # 契約
    /// - 拒む: デコーダーでなければ `NotWicObject` で、OnLoad で終わりまで読んでいないゲームの流れの GIF は `ForeignStream` で止まる。書けなければ access violation
    /// - 後: 出力先の NULL は E_INVALIDARG。GIF でなければ WINCODEC_ERR_UNSUPPORTEDOPERATION。GIF はファイルの全体の読み手を作って書き S_OK @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::creating::tests::only_gif_decoders_have_a_reader)
    fn start(mut state: State<'_>, (this, out): Self::Args) -> Result<Making, Halt> {
        let container = state.decoding(this)?.file.container;
        started((|| {
            given(out.at().get())?;
            match container {
                Container::Gif => Ok((state.reader(this.0, None)?, out)),
                Container::Bmp | Container::Ico | Container::Jpeg | Container::Png | Container::Tiff => Err(Refusal::UnsupportedOperation.into()),
            }
        })())
    }

    fn resume(state: State<'_>, next: Handed, address: u32) -> Result<Making, Halt> {
        handed(state, next, address)
    }
}

/// IWICBitmapFrameDecode::GetMetadataQueryReader。
pub struct FrameReader;

impl Operation for FrameReader {
    type Args = (ComObject, WordOut);
    type State<'a> = State<'a>;
    type Ask = NewWicObject;
    type Next = Handed;

    /// # 契約
    /// - 拒む: 絵でなければ `NotWicObject` で、OnLoad で終わりまで読んだ GIF でないゲームの流れの絵は `ForeignStream` で止まる。書けなければ access violation
    /// - 後: 出力先の NULL は E_INVALIDARG。BMP と ICO は WINCODEC_ERR_UNSUPPORTEDOPERATION。TIFF は `UnmeasuredFile` で止まり、他は絵の読み手を作って書き S_OK @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::creating::tests::bmp_frames_have_no_reader)
    fn start(mut state: State<'_>, (this, out): Self::Args) -> Result<Making, Halt> {
        let (decoding, number) = framed(state.objects, this.0).map_err(|_| foreign())?;
        let container = decoding.file.container;
        started((|| {
            given(out.at().get())?;
            match container {
                Container::Bmp | Container::Ico => Err(Refusal::UnsupportedOperation.into()),
                Container::Gif | Container::Jpeg | Container::Png => Ok((state.reader(this.0, Some(number))?, out)),
                // TIFF の絵のメタデータの並びは測っていない。
                Container::Tiff => Err(Stop::Halted(Halt::Refused(WindowscodecsCase::UnmeasuredFile.into()))),
            }
        })())
    }

    fn resume(state: State<'_>, next: Handed, address: u32) -> Result<Making, Halt> {
        handed(state, next, address)
    }
}
