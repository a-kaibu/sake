//! 書体とファイルの方法を順に呼ぶ。

use sake_num::{guid, host_len};
use sake_winapi::args::ComObject;
use sake_winapi::guest::Guest;
use sake_winapi::invoke::{Argument, Invoke, Returned, Slot};
use sake_winapi::step::{Halt, Step};
use sake_winapi::word::Word;

use super::{Glyphing, Run, Stepped, Waiting, done};
use crate::cases::D2d1Case;
use crate::drawing::refused;
use crate::paints::Painter;
use crate::text::file_name;

/// IDWriteRenderingParams の読む方法の番号と、float を返すか。ガンマ・コントラスト・ClearType の強さ・画素の並び・方法の順。
const READS: [(u32, bool); 5] = [(3, true), (4, true), (5, true), (6, false), (7, false)];

/// IDWriteFontFace::GetFiles。
const GET_FILES: Slot = Slot(4);
/// IDWriteFontFace::GetIndex。
const GET_INDEX: Slot = Slot(5);
/// IDWriteFontFace::GetSimulations。
const GET_SIMULATIONS: Slot = Slot(6);
/// IDWriteFontFile::GetReferenceKey。
const GET_REFERENCE_KEY: Slot = Slot(3);
/// IDWriteFontFile::GetLoader。
const GET_LOADER: Slot = Slot(4);
/// IDWriteLocalFontFileLoader::GetFilePathFromKey。
const GET_FILE_PATH: Slot = Slot(5);
/// 道筋を受ける場所の文字の数。
const PATH_ROOM: u32 = 260;

/// 物 `object` の `slot` 番目を `rest` で呼ぶ。
fn invoke(guest: &mut Guest<'_>, object: u32, slot: Slot, rest: Vec<Argument>) -> Result<Invoke, Halt> {
    Invoke::method(guest, (ComObject(object), Word::Narrow), slot, rest)
}

/// 物 `object` の方法を呼び、戻ったら `next` を続ける。
fn calls(guest: &mut Guest<'_>, object: u32, slot: Slot, rest: Vec<Argument>, next: Waiting) -> Stepped {
    Ok(Step::Ask(Glyphing::Call(invoke(guest, object, slot, rest)?), next))
}

/// 描画の設定があれば値を一つずつ読み、読み終えたら (無ければすぐに) 書体を尋ね始める。
pub(super) fn tuned(guest: &mut Guest<'_>, run: Run) -> Stepped {
    match READS.get(run.read.len()).filter(|_| run.params != 0) {
        Some(&(slot, true)) => {
            let call = invoke(guest, run.params, Slot(slot), Vec::new())?;
            Ok(Step::Ask(Glyphing::Single(call), Waiting::Tuned(run)))
        }
        Some(&(slot, false)) => calls(guest, run.params, Slot(slot), Vec::new(), Waiting::Tuned(run)),
        None => calls(guest, run.face, GET_SIMULATIONS, Vec::new(), Waiting::Simulated(run)),
    }
}

/// 4 バイトの場所。
fn room() -> Argument {
    Argument::Block(vec![0; 4])
}

/// 書体かファイルの方法が渡した場所の `at` 番目の語。
fn word(returned: &Returned, at: usize) -> Result<u32, Halt> {
    let bytes = returned.blocks.get(at).and_then(|bytes| bytes.first_chunk());
    bytes.map(|word| u32::from_le_bytes(*word)).ok_or_else(|| refused(D2d1Case::UnmeasuredText))
}

/// 失敗した書体は測っていない。
fn succeeded(returned: &Returned) -> Result<(), Halt> {
    if returned.value & 0x8000_0000 == 0 { Ok(()) } else { Err(refused(D2d1Case::UnmeasuredText)) }
}

/// 尋ねるのに使った物を後ろから返し、返し終えたら面の番号を聞く。
fn released(guest: &mut Guest<'_>, run: Run, mut held: Vec<u32>, name: Vec<u16>) -> Stepped {
    if let Some(object) = held.pop() {
        calls(guest, object, Slot::RELEASE, Vec::new(), Waiting::Releasing { run, held, name })
    } else {
        let face = run.face;
        calls(guest, face, GET_INDEX, Vec::new(), Waiting::Indexed { run, name })
    }
}

/// 方法の戻りを受けて、次を決める。
pub(super) fn resume(mut writing: Painter<'_>, next: Waiting, returned: &Returned) -> Stepped {
    let guest = &mut writing.guest;
    match next {
        Waiting::Tuned(mut run) => {
            run.read.push(returned.value);
            tuned(guest, run)
        }
        Waiting::Simulated(run) => {
            if returned.value != 0 {
                return Err(refused(D2d1Case::UnmeasuredText));
            }
            let face = run.face;
            calls(guest, face, GET_FILES, vec![Argument::Block(1_u32.to_le_bytes().to_vec()), room()], Waiting::Filed(run))
        }
        Waiting::Filed(run) => {
            succeeded(returned)?;
            let file = word(returned, 1)?;
            calls(guest, file, GET_REFERENCE_KEY, vec![room(), room()], Waiting::Keyed { run, file })
        }
        Waiting::Keyed { run, file } => {
            succeeded(returned)?;
            let key = [word(returned, 0)?, word(returned, 1)?];
            calls(guest, file, GET_LOADER, vec![room()], Waiting::Loaded { run, file, key })
        }
        Waiting::Loaded { run, file, key } => {
            succeeded(returned)?;
            let loader = word(returned, 0)?;
            let local = guid(0xB2D9F3EC_C9FE_4A11_A2EC_D86208F7C0A2).to_vec();
            calls(guest, loader, Slot::QUERY_INTERFACE, vec![Argument::Block(local), room()], Waiting::Queried { run, file, key, loader })
        }
        Waiting::Queried { run, file, key: [key, size], loader } => {
            succeeded(returned)?;
            let local = word(returned, 1)?;
            let path = Argument::Block(vec![0; host_len(PATH_ROOM.wrapping_mul(2))]);
            let rest = vec![Argument::Value(key), Argument::Value(size), path, Argument::Value(PATH_ROOM)];
            calls(guest, local, GET_FILE_PATH, rest, Waiting::Pathed { run, held: vec![file, loader, local] })
        }
        Waiting::Pathed { run, held } => {
            succeeded(returned)?;
            let name = returned.blocks.first().map(|bytes| file_name(bytes)).ok_or_else(|| refused(D2d1Case::UnmeasuredText))?;
            released(guest, run, held, name)
        }
        Waiting::Releasing { run, held, name } => released(guest, run, held, name),
        Waiting::Indexed { run, name } => Ok(Step::Ask(Glyphing::Draw { run, name, index: returned.value }, Waiting::Drawn)),
        Waiting::Drawn => done(),
    }
}
