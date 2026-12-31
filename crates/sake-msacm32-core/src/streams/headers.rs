//! ACMSTREAMHEADER を読み、用意し、下ろし、変換する。

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_winapi::args::{AcmHandle, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Step, refuse_fault};

use super::{own_flow, used};
use crate::driven::{Call, Drive, Driven, Turn, View, put};
use crate::adpcm::Strides;
use crate::answers::{INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE};
use crate::calls::plain;
use crate::cases::Msacm32Case;
use crate::drivers::{self, FLAGS, GIVEN, KEPT, ROOM, StreamHead};
use crate::format::Manner;
use crate::host::{DONE, PREPARED, Status};
use crate::state::Buffers;
use crate::state::handles::{Handles, Head};

/// ACMERR_UNPREPARED。
pub const UNPREPARED: u32 = 0x202;
/// ACMSTREAMHEADER のバイト数。
pub const HEADER: u32 = 84;
/// ACM_STREAMCONVERTF_BLOCKALIGN と、受け取る全ての旗 (START と END を加えたもの)。
const CONVERT_BLOCKALIGN: u32 = 4;
/// ACM_STREAMCONVERTF_START。
const CONVERT_START: u32 = 0x10;
const CONVERT_FLAGS: u32 = 0x34;

/// ゲストの ACMSTREAMHEADER の、流れの関数が見る欄。
#[derive(Clone, Copy, Debug)]
struct Header {
    size: u32,
    status: u32,
    buffers: Buffers,
}

fn read(guest: &mut Guest<'_>, at: Va) -> Result<Header, Halt> {
    let [size, status, _, source, given, _, _, target, room] = refuse_fault(guest.words::<9>(at), Msacm32Case::UnreadableArgs)?;
    Ok(Header { size, status, buffers: Buffers { source, given, target, room } })
}

/// 流れと旗と頭の番地を確かめて頭を読む。拒めばその値。
fn handed(view: &mut View<'_>, handle: u32, at: Va, flags: u32) -> Result<Result<Header, u32>, Halt> {
    let answer = plain(view.handles.streaming(handle), flags);
    if answer != NOERROR {
        return Ok(Err(answer));
    }
    if at.get() == 0 {
        return Ok(Err(INVALPARAM));
    }
    read(&mut view.guest, at).map(Ok)
}

/// 頭の、用意した流れと元と先を覚える欄 (dwReservedDriver の後ろ) を書く。
fn keep(guest: &mut Guest<'_>, at: Va, kept: Option<(u32, Buffers)>) -> Result<(), Halt> {
    let words = kept.map(|(handle, now)| [handle, now.source, now.given, now.target, now.room]).absent(Absent::Unset, [0; 5]);
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    put(guest, Va::new(at.get().wrapping_add(KEPT)), &bytes)
}

fn word(guest: &mut Guest<'_>, at: Va, offset: u32, value: u32) -> Result<(), Halt> {
    put(guest, Va::new(at.get().wrapping_add(offset)), &value.to_le_bytes())
}

const fn done(value: u32) -> Turn {
    Step::Done(Answer::new(value))
}

fn prepared(handles: &Handles, handle: u32, at: Va) -> Option<Buffers> {
    handles.prepared(Head { handle, at: at.get() })
}

/// acmStreamPrepareHeader。
pub type Prepare = Driven<PrepareCall>;

/// [`Prepare`] の中身。
pub enum PrepareCall {}

impl Call for PrepareCall {
    type State<'a> = View<'a>;
    type Args = (AcmHandle, Va, Flags);

    fn start(mut view: View<'_>, (handle, at, flags): Self::Args) -> Result<Turn, Halt> {
        let header = match handed(&mut view, handle.0, at, flags.0)? {
            Ok(header) => header,
            Err(answer) => return Ok(done(answer)),
        };
        let buffers = header.buffers;
        if header.size < HEADER || buffers.source == 0 || buffers.target == 0 || buffers.given == 0 {
            return Ok(done(INVALPARAM));
        }
        if header.status & PREPARED != 0 {
            return Ok(done(NOERROR));
        }
        if let Some(begun) = own_flow(view.handles, handle.0) {
            let head = StreamHead { at: at.get(), status: header.status, buffers };
            return Ok(Step::Ask(Drive(drivers::Operation::Prepare { handle: handle.0, begun, head }), ()));
        }
        let Some(conversion) = view.handles.streams.get(&handle.0).map(|stream| stream.conversion) else { return Ok(done(INVALHANDLE)) };
        if conversion.forward(buffers.given).is_none() {
            return Ok(Step::Done(used(&conversion, NOTPOSSIBLE)));
        }
        keep(&mut view.guest, at, Some((handle.0, buffers)))?;
        word(&mut view.guest, at, 4, header.status | PREPARED)?;
        if let Some(stream) = view.handles.streams.get_mut(&handle.0) {
            stream.prepared.insert(at.get(), buffers);
        }
        Ok(Step::Done(used(&conversion, NOERROR)))
    }
}

/// acmStreamUnprepareHeader。
pub type Unprepare = Driven<UnprepareCall>;

/// [`Unprepare`] の中身。
pub enum UnprepareCall {}

impl Call for UnprepareCall {
    type State<'a> = View<'a>;
    type Args = (AcmHandle, Va, Flags);

    fn start(mut view: View<'_>, (handle, at, flags): Self::Args) -> Result<Turn, Halt> {
        let header = match handed(&mut view, handle.0, at, flags.0)? {
            Ok(header) => header,
            Err(answer) => return Ok(done(answer)),
        };
        if header.status & PREPARED == 0 {
            return Ok(done(UNPREPARED));
        }
        let Some(before) = prepared(view.handles, handle.0, at) else { return Ok(done(INVALHANDLE)) };
        if let Some(begun) = own_flow(view.handles, handle.0) {
            let head = StreamHead { at: at.get(), status: header.status, buffers: header.buffers };
            return Ok(Step::Ask(Drive(drivers::Operation::Unprepare { handle: handle.0, begun, head, before }), ()));
        }
        let conversion = view.handles.streams.get_mut(&handle.0).map(|stream| {
            stream.prepared.remove(&at.get());
            stream.conversion
        });
        let Some(conversion) = conversion else { return Ok(done(INVALHANDLE)) };
        word(&mut view.guest, at, FLAGS, 0)?;
        keep(&mut view.guest, at, None)?;
        word(&mut view.guest, at, GIVEN, before.given)?;
        word(&mut view.guest, at, ROOM, before.room)?;
        word(&mut view.guest, at, 4, Status(header.status).unprepared())?;
        Ok(Step::Done(used(&conversion, if before == header.buffers { NOERROR } else { INVALPARAM })))
    }
}

/// acmStreamConvert。
pub type Convert = Driven<ConvertCall>;

/// [`Convert`] の中身。
pub enum ConvertCall {}

impl Call for ConvertCall {
    type State<'a> = View<'a>;
    type Args = (AcmHandle, Va, Flags);

    fn start(mut view: View<'_>, (handle, at, flags): Self::Args) -> Result<Turn, Halt> {
        if !view.handles.streaming(handle.0) {
            return Ok(done(INVALHANDLE));
        }
        if at.get() == 0 {
            return Ok(done(INVALPARAM));
        }
        let header = read(&mut view.guest, at)?;
        if header.status & PREPARED == 0 {
            return Ok(done(UNPREPARED));
        }
        word(&mut view.guest, at, 20, 0)?;
        word(&mut view.guest, at, 36, 0)?;
        let Some(before) = prepared(view.handles, handle.0, at) else { return Ok(done(INVALHANDLE)) };
        if flags.0 & !CONVERT_FLAGS != 0 {
            return Ok(done(INVALFLAG));
        }
        let now = header.buffers;
        if !before.hold(&now) {
            return Ok(done(INVALPARAM));
        }
        if let Some(begun) = own_flow(view.handles, handle.0) {
            let head = StreamHead { at: at.get(), status: header.status, buffers: now };
            return Ok(Step::Ask(Drive(drivers::Operation::Convert { begun, head, flags: flags.0 }), ()));
        }
        let Some(open) = view.handles.streams.get(&handle.0) else { return Ok(done(INVALHANDLE)) };
        let (conversion, care, kept) = (open.conversion, open.care, open.strides);
        word(&mut view.guest, at, FLAGS, flags.0)?;
        let source = refuse_fault(view.guest.read_vec(Va::new(now.source), host_len(now.given)), Msacm32Case::UnreadableArgs)?;
        let mut strides = if flags.0 & CONVERT_START == 0 { kept } else { Strides::default() };
        let manner = Manner { whole: flags.0 & CONVERT_BLOCKALIGN != 0, care };
        let converted = conversion.convert(&source, now.room, manner, &mut strides).ok_or(Halt::Broken(sake_core::end::Broken::State("変換の大きさ")))?;
        if let Some(open) = view.handles.streams.get_mut(&handle.0) {
            open.strides = strides;
        }
        put(&mut view.guest, Va::new(now.target), &converted.bytes)?;
        word(&mut view.guest, at, 4, header.status | DONE)?;
        word(&mut view.guest, at, 20, converted.used)?;
        word(&mut view.guest, at, 36, converted.wrote)?;
        Ok(Step::Done(used(&conversion, NOERROR)))
    }
}
