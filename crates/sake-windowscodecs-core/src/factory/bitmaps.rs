//! 工場がビットマップを作る方法。
//!
//! 全て Windows 実機 (guest/wicbitmap.golden) で測った。画素のブロックはプロセスのヒープに取る。

use sake_image::{Format, Palette, Size};
use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{ComObject, DataLength, EnumNumber, Span};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::guestly::pointed;
use crate::answering::{Stop, foreign, given, settled};
use crate::bitmap::{Bitmap, Held, Pixels};
use crate::buffer::{Lines, aligned, cached, wide_enough};
use crate::cases::WindowscodecsCase;
use crate::format::format_of;
use crate::grid::Grid;
use crate::listed::Listed;
use crate::lock::Locks;
use crate::object::Object;
use crate::refusal::Refusal;
use crate::source::Objects;
use super::components::Component;

#[cfg(test)]
mod tests;

/// 作る途中で殻に頼むこと。
#[derive(Debug)]
pub enum Wanted {
    /// 0 で埋めたブロック。取れなければ `None`。
    Zeroed(u32),
    /// 画素を持つビットマップの使う DLL を読み込む。
    Loaded,
    /// 参照 1 の物を作る。そのポインタを返す。
    Object(Box<Object>),
}

impl Ask for Wanted {
    type Reply = Option<u32>;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 0 の画素のブロックを取った。
    Blank {
        /// 大きさ。
        size: Size,
        /// 画素の形式。
        format: Format,
        /// 行の幅。
        stride: u32,
        /// 画素を使う DLL を今読み込む。
        now: bool,
        /// ポインタの出力先。
        out: WordOut,
    },
    /// 写す画素のブロックを取った。
    Filled {
        /// 大きさ。
        size: Size,
        /// 画素の形式。
        format: Format,
        /// 横と縦の解像度 (double の小さい桁の語から)。
        resolution: [u32; 4],
        /// 行の幅。
        stride: u32,
        /// 呼んだ側の画素。
        pixels: Vec<u8>,
        /// ポインタの出力先。
        out: WordOut,
    },
    /// DLL を読み込んだ。
    Load {
        /// 作るビットマップ。
        bitmap: Bitmap,
        /// ポインタの出力先。
        out: WordOut,
    },
    /// 物を作った。
    Made(WordOut),
}

/// ビットマップを作る方法の借りる状態。
pub struct State<'a> {
    /// WIC の物の表。
    pub objects: &'a Objects,
    /// 読んだ部品の表。
    pub listed: &'a mut Listed,
    /// GUID の部品。
    pub component: fn([u8; 16]) -> Component,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// 途中の拒みの答え。`fresh` なら部品の表を初めて読んだので最後のエラーを 0 にする。
pub(crate) fn answered(stop: Stop, fresh: bool) -> Result<Answer, Halt> {
    let answer = settled(Err(stop))?;
    Ok(if fresh { Answer::fail(WinError::SUCCESS, answer.value) } else { answer })
}

/// 工場で、出力先が NULL でないこと。
fn checked(state: &State<'_>, this: ComObject, out: WordOut) -> Result<(), Stop> {
    if !matches!(state.objects.kind_ref(this.0), Some(Object::Factory)) {
        return Err(Stop::Halted(foreign()));
    }
    Ok(given(out.at().get())?)
}

/// 空でない大きさ。
///
/// # 契約
/// - 拒む: 幅か高さが 0 なら `InvalidArgument`
/// - 後: 渡した幅と高さ @test(sake_windowscodecs_core::factory::bitmaps::tests::an_empty_picture_is_refused)
const fn sized(width: u32, height: u32) -> Result<Size, Refusal> {
    if width == 0 || height == 0 { Err(Refusal::InvalidArgument) } else { Ok(Size { width, height }) }
}

/// 番地の GUID の形式。知らない形式は部品の表を引いて断る。
pub(super) fn format_at(state: &mut State<'_>, at: Va, fresh: &mut bool) -> Result<Format, Stop> {
    let guid = state.guest.read::<16>(at)?;
    if let Some(format) = format_of(guid) {
        return Ok(format);
    }
    if (state.component)(guid) == Component::Format {
        return Err(Stop::Halted(Halt::Refused(WindowscodecsCase::UnmeasuredFormat.into())));
    }
    *fresh = state.listed.reach(Listed::Everything);
    Err(Stop::Refused(Refusal::ComponentNotFound))
}


/// ビットマップの物を作る頼み。
fn making(size: Size, format: Format, palette: Option<Palette>, held: Held, out: WordOut) -> Step<Wanted, Next> {
    let bitmap = Bitmap { size, format, resolution: [0; 4], palette, locks: Locks::Free, pixels: Pixels::Held(held) };
    Step::Ask(Wanted::Object(Box::new(Object::Bitmap(bitmap))), Next::Made(out))
}

/// ブロックを取った後と、物を作った後。
pub(crate) fn resume(mut state: State<'_>, next: Next, reply: Option<u32>) -> Stepped {
    let Some(reply) = reply else { return answered(Stop::Refused(Refusal::OutOfMemory), false).map(Step::Done) };
    match next {
        Next::Blank { size, format, stride, now, out } => {
            let palette = matches!(format, Format::Index(_)).then(Palette::default);
            let held = Held { at: reply, stride };
            if now {
                let bitmap = Bitmap { size, format, resolution: [0; 4], palette, locks: Locks::Free, pixels: Pixels::Held(held) };
                return Ok(Step::Ask(Wanted::Loaded, Next::Load { bitmap, out }));
            }
            Ok(making(size, format, palette, held, out))
        }
        Next::Filled { size, format, resolution, stride, pixels, out } => {
            state.guest.write(Va::new(reply), &pixels)?;
            let bitmap = Bitmap { size, format, resolution, palette: None, locks: Locks::Free, pixels: Pixels::Held(Held { at: reply, stride }) };
            Ok(Step::Ask(Wanted::Object(Box::new(Object::Bitmap(bitmap))), Next::Made(out)))
        }
        Next::Load { bitmap, out } => Ok(Step::Ask(Wanted::Object(Box::new(Object::Bitmap(bitmap))), Next::Made(out))),
        Next::Made(out) => {
            pointed(&mut state.guest, out, reply)?;
            Ok(Step::Done(Answer::new(0)))
        }
    }
}

/// IWICImagingFactory::CreateBitmap。
pub struct CreateBitmap;

impl Operation for CreateBitmap {
    type Args = (ComObject, Span, Span, Va, EnumNumber, WordOut);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 工場でない物は `NotWicObject` で、登録されていて測っていない形式は `UnmeasuredFormat` で止まる。形式を読めないか出力先に書けなければ access violation
    /// - 後: 拒みは出力先の NULL、[`crate::buffer::cached`]、0 の幅か高さ、知らない形式、2^32 バイト以上の画素の順で、出力先は触らない。他は 0 の画素・0 の解像度のビットマップを作り、索引の形式は色の無いパレットを持つ @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::bitmaps::tests::a_blank_bitmap_is_made_after_its_block)
    fn start(mut state: State<'_>, (this, width, height, format, option, out): Self::Args) -> Stepped {
        let mut fresh = false;
        let planned = checked(&state, this, out).and_then(|()| {
            let now = cached(option.0)?;
            let size = sized(width.0, height.0)?;
            let format = format_at(&mut state, format, &mut fresh)?;
            let stride = aligned(format.row_bytes(size.width))?;
            let bytes = u32::try_from(Grid { at: 0, stride }.area(size.height)).map_err(|_| Refusal::ValueOverflow)?;
            Ok((Wanted::Zeroed(bytes), Next::Blank { size, format, stride, now, out }))
        });
        match planned {
            Ok((wanted, next)) => Ok(Step::Ask(wanted, next)),
            Err(stop) => answered(stop, fresh).map(Step::Done),
        }
    }

    fn resume(state: State<'_>, next: Next, reply: Option<u32>) -> Stepped {
        resume(state, next, reply)
    }
}

/// IWICImagingFactory::CreateBitmapFromMemory。
pub struct CreateBitmapFromMemory;

impl Operation for CreateBitmapFromMemory {
    type Args = (ComObject, Span, Span, Va, DataLength, DataLength, Va, WordOut);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 工場でない物は `NotWicObject` で止まる。画素を読めないか出力先に書けなければ access violation
    /// - 後: 断るときは出力先に NULL を書く。画素の NULL・0 の幅か高さ・一行に足りない行の幅は E_INVALIDARG、足りない大きさは WINCODEC_ERR_INSUFFICIENTBUFFER。他は渡した行の幅のままの写しを持つビットマップを作る (索引の形式もパレットは持たない) @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::bitmaps::tests::the_given_rows_are_copied)
    fn start(mut state: State<'_>, (this, width, height, format, stride, size, data, out): Self::Args) -> Stepped {
        let mut fresh = false;
        let planned = checked(&state, this, out).and_then(|()| {
            pointed(&mut state.guest, out, 0)?;
            given(data.get())?;
            let picture = sized(width.0, height.0)?;
            let format = format_at(&mut state, format, &mut fresh)?;
            let row = format.row_bytes(width.0);
            wide_enough(row, stride.0)?;
            let lines = Lines { row, stride: stride.0, height: height.0 };
            lines.long_enough(size.0)?;
            let bytes = u32::try_from(lines.span()).map_err(|_| Refusal::ValueOverflow)?;
            let pixels = state.guest.read_vec(data, usize::try_from(bytes).map_err(|_| Refusal::ValueOverflow)?)?;
            Ok((Wanted::Zeroed(bytes), Next::Filled { size: picture, format, resolution: [0; 4], stride: stride.0, pixels, out }))
        });
        match planned {
            Ok((wanted, next)) => Ok(Step::Ask(wanted, next)),
            Err(stop) => answered(stop, fresh).map(Step::Done),
        }
    }

    fn resume(state: State<'_>, next: Next, reply: Option<u32>) -> Stepped {
        resume(state, next, reply)
    }
}
