//! 読み終えた見出しからデコーダーを作る。


use crate::incoming::sniffing::Sniffing;
use sake_core::end::Broken;
use sake_image::{File, Unread};
use sake_save::Save;
use sake_winapi::step::{Halt, Step};

use super::{Animation, Extra, Found, Making, Next, State, Stepped, Stream, Walking, Wanted, asked, unmeasured};
use crate::decoder::idat::{Chunk, Idat};
use crate::incoming::bitmap::Bitmap;
use crate::incoming::jpeg::Jpeg;
use crate::incoming::markers::{Marked, Markers};
use crate::incoming::onload::{Walk, Within};
use crate::incoming::{Answer, Next as Opened, Opened as Read};
use crate::refusal::{code, faulted};

/// 読み終えた見出し。
#[derive(Clone, Debug, Save)]
pub(super) struct Head {
    /// 呼ばれたときの流れの位置。
    pub(super) base: u64,
    /// 初めの画素の塊の位置。
    pub(super) at: u64,
    /// その中身の長さ。
    pub(super) len: u32,
    /// 画素の塊の名前で終わる、ファイルの頭。
    pub(super) data: Vec<u8>,
    /// 流れの大きさ。
    pub(super) size: u64,
}

/// 見出しを読み終えた後。読めるファイルなら、OnLoad は塊をたどってから、ほかはすぐデコーダーを作る。読めなければ流れを返して
/// 断る。
pub(super) fn finished(state: &mut State<'_>, mut making: Making, opened: &Read) -> Stepped {
    let data = opened.file().ok_or_else(unmeasured)?;
    match File::head_of_png(&data) {
        Ok(_) => {}
        Err(Unread::Fault(fault)) => return given_up(state, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unmeasured()),
    }
    let [a, b, c, d, ..] = opened.pixels;
    let head = Head { base: opened.base, at: opened.at, len: u32::from_be_bytes([a, b, c, d]), size: opened.size, data };
    if !making.on_load {
        return made(&making, head);
    }
    let color = opened.chunks.iter().find(|chunk| chunk.header.ends_with(b"iCCP"));
    let (walk, ask) = Walk::new(Within { base: opened.base, size: opened.size }, color);
    making.walking = Some(Walking { walk, head, reading: None });
    asked(&mut state.guest, state.word, making, ask)
}

/// デコーダーを作ることを頼む。
fn handed(making: &Making, base: u64, data: Vec<u8>, file: File, extra: Extra) -> Stepped {
    let found = Found { stream: making.stream, out: making.out, base, data, file, extra };
    Ok(Step::Ask(Wanted::Hand(Box::new(found)), Next::Handed))
}

/// 読み終えた見出しの PNG のデコーダーを作る。
pub(super) fn made(making: &Making, head: Head) -> Stepped {
    let file = File::head_of_png(&head.data).map_err(|_| Halt::Broken(Broken::State("一度読めた PNG の見出し")))?;
    let idat = Idat::new(Chunk { at: head.at, len: head.len }, head.size);
    handed(making, head.base, head.data, file, Extra::Png(Box::new(idat)))
}

/// BMP の見出しを読み終えた後。読めるファイルならデコーダーを作り、読めなければ流れを返して断る。
///
/// WICDecodeMetadataCacheOnLoad でも呼び順と次の名乗りの大きさは変わらない (実機で測った)。
pub(super) fn bitmapped(state: &mut State<'_>, making: Making, found: Bitmap) -> Stepped {
    let file = match File::head_of_bmp(&found.bytes, found.size) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return given_up(state, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unmeasured()),
    };
    handed(&making, found.base, found.bytes, file, Extra::Bitmap)
}

/// GIF を読み終えた後 (OnDemand は最初の絵まで、OnLoad は終わりまで)。画素は写すときに読む。
pub(super) fn animated(state: &mut State<'_>, making: Making, base: u64, animation: Animation) -> Stepped {
    let head = animation.outline();
    let file = match File::read(&head) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return given_up(state, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unmeasured()),
    };
    handed(&making, base, head, file, Extra::Gif(Box::new(animation)))
}

/// JPEG の見出しを読み終えた後。OnLoad は塊の読み手の呼び順をたどってから、ほかはすぐデコーダーを作る。
pub(super) fn photographed(state: &mut State<'_>, mut making: Making, found: Jpeg) -> Stepped {
    if !making.on_load {
        return pictured(state, making, found);
    }
    let (markers, ask) = Markers::new(&found).ok_or_else(unmeasured)?;
    making.marking = Some(markers);
    asked(&mut state.guest, state.word, making, ask)
}

/// 塊の読み手の呼び出しの答えを受けた後。
pub(super) fn marked(state: &mut State<'_>, mut making: Making, mut markers: Markers, answer: &Answer) -> Stepped {
    let next = markers.step(answer);
    if markers.made_readers() {
        *state.sniffing = Sniffing::read();
    }
    match next {
        Marked::Ask(ask) => {
            making.marking = Some(markers);
            asked(&mut state.guest, state.word, making, ask)
        }
        Marked::Done => pictured(state, making, markers.found()),
        Marked::Failed(result) => given_up(state, making, result),
        Marked::Unmeasured => Err(unmeasured()),
    }
}

/// JPEG のデコーダーを作る。読めなければ流れを返して断る。
fn pictured(state: &mut State<'_>, making: Making, found: Jpeg) -> Stepped {
    let file = match File::read(&found.bytes) {
        Ok(file) => file,
        Err(Unread::Fault(fault)) => return given_up(state, making, code(faulted(fault))),
        Err(Unread::Unmeasured) => return Err(unmeasured()),
    };
    let stream = Stream::new(found.bytes.clone(), found.size);
    handed(&making, found.base, found.bytes, file, Extra::Jpeg(Box::new(stream)))
}

/// 流れを返してから `result` で断る。
pub(super) fn given_up(state: &mut State<'_>, mut making: Making, result: u32) -> Stepped {
    match making.opening.give_up(result) {
        Opened::Ask(ask) => asked(&mut state.guest, state.word, making, ask),
        Opened::Opened(_) | Opened::Bitmap(_) | Opened::Jpeg(_) | Opened::Gif { .. } | Opened::Animated { .. } | Opened::Refused(_) | Opened::Accepted | Opened::Unmeasured => Err(Halt::Broken(Broken::State("断りの呼び順")).into()),
    }
}
