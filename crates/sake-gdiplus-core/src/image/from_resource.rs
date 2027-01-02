//! 資源のビットマップから作る絵 (guest/gdipres.golden)。資源の画素と色の並びのまま、下の行から並ぶ絵になる。

use sake_core::end::Case;
use sake_gdiplus_rules::pixel::dib::{Dib, HEAD, Layout, resource_dib, resource_palette};
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::Plane;
use sake_gdiplus_rules::status::Status;
use sake_pe::Key;
use sake_save::Save;
use sake_user32_core::tableask::name_at;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Hinstance, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::State;
use crate::image::create::{owned_size, with_block};
use crate::image::from_gdi::{bottom_up, hold};
use crate::image::leave::lost;
use crate::objects::{answer, give_nothing, refused};

/// モジュールに無い資源の名前 (ERROR_RESOURCE_NAME_NOT_FOUND)。
const NAME_NOT_FOUND: WinError = WinError::RESOURCE_NAME_NOT_FOUND;
/// モジュールでないハンドル (ERROR_RESOURCE_DATA_NOT_FOUND)。
const DATA_NOT_FOUND: WinError = WinError::RESOURCE_DATA_NOT_FOUND;

/// 資源を引くかメモリを確保する頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResourceAsk {
    /// モジュール `module` (0 でない) の RT_BITMAP の資源 `key` の中身の番地を引く。
    Find {
        /// モジュール。
        module: u32,
        /// 資源の名前。
        key: Key,
    },
    /// 画素のメモリを確保する。
    Pixels(Allocate),
}

/// 資源の在りか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// 中身の番地。
    At(u32),
    /// 資源が無い。
    Missing,
    /// モジュールでないハンドル。
    NotModule,
}

/// [`ResourceAsk`] の答え。
#[derive(Debug, PartialEq, Eq)]
pub enum ResourceReply {
    /// 資源の在りか。
    Found(Found),
    /// 確保したブロック。
    Pixels(Option<Vec<u32>>),
}

impl Ask for ResourceAsk {
    type Reply = ResourceReply;
}

/// 確保の前に決まった、写す画素。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 作る絵の画素の並び (上から下、`scan0` はまだ 0)。
    plane: Plane,
    /// 絵の色表。
    palette: Palette,
    /// 資源の画素の番地。
    bits: u32,
    /// 出力先の番地。
    out: u32,
}

/// 頼みの答えを受けた後にすること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 資源の見出しを読む。出力先の番地を持つ。
    Read(u32),
    /// 画素を写す。
    Copy(Copying),
}

/// `GdipCreateBitmapFromResource(モジュール, 名前, 出力先)`。
///
/// # 契約
/// - 拒む: 測っていない見出しと圧縮は `ResourceBitmap`、大き過ぎる画素は `HugeImage`、番号が尽きれば `ObjectsRunOut`、読めないか書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter で出力先に触れない。資源が無いかモジュールが NULL なら NULL を書いて InvalidParameter (最後のエラーは ERROR_RESOURCE_NAME_NOT_FOUND)、モジュールでなければ最後のエラーは ERROR_RESOURCE_DATA_NOT_FOUND。32 ビットの BI_BITFIELDS は NULL を書いて InvalidParameter。他は資源の画素と色の並びの絵のポインタを書いて Ok で、画素の確保に失敗すれば NULL を書いて最後のエラーは ERROR_NOT_ENOUGH_MEMORY の InvalidParameter @test(sake::guests gdipres::the_default_host_matches_windows)
pub struct CreateFromResource;

impl Operation for CreateFromResource {
    type Args = (Hinstance, Va, Va);
    type State<'a> = State<'a>;
    type Ask = ResourceAsk;
    type Next = Next;

    fn start(mut state: State<'_>, (module, name, out): Self::Args) -> Result<Step<ResourceAsk, Next>, Halt> {
        if let Some(status) = refused(state.running, &[out]) {
            return Ok(Step::Done(answer(status)));
        }
        if module.0 == 0 {
            return Ok(Step::Done(missing(&mut state.guest, out, NAME_NOT_FOUND)?));
        }
        let key = name_at::<Wide>(state.guest.reborrow(), name)?;
        Ok(Step::Ask(ResourceAsk::Find { module: module.0, key }, Next::Read(out.get())))
    }

    fn resume(mut state: State<'_>, next: Next, reply: ResourceReply) -> Result<Step<ResourceAsk, Next>, Halt> {
        match (next, reply) {
            (Next::Read(out), ResourceReply::Found(found)) => {
                let out = Va::new(out);
                match found {
                    Found::At(at) => read(state, at, out),
                    Found::Missing => Ok(Step::Done(missing(&mut state.guest, out, NAME_NOT_FOUND)?)),
                    Found::NotModule => Ok(Step::Done(missing(&mut state.guest, out, DATA_NOT_FOUND)?)),
                }
            }
            (Next::Copy(next), ResourceReply::Pixels(reply)) => copy(state, next, reply),
            (Next::Read(_), ResourceReply::Pixels(_)) | (Next::Copy(_), ResourceReply::Found(_)) => Err(Halt::Broken(lost())),
        }
    }
}

/// 出力先に NULL を書き、最後のエラーを `error` にして InvalidParameter。
fn missing(guest: &mut Guest<'_>, out: Va, error: WinError) -> Result<Answer, Halt> {
    give_nothing(guest, Status::InvalidParameter, out)?;
    Ok(Answer::fail(error, Status::InvalidParameter.code()))
}

/// 番地 `start` の詰めた DIB の見出しと色表を読み、画素のメモリを頼む。
fn read(mut state: State<'_>, start: u32, out: Va) -> Result<Step<ResourceAsk, Next>, Halt> {
    let mut head = [0; HEAD];
    state.guest.read_into(Va::new(start), &mut head)?;
    let layout = match resource_dib(&head) {
        Dib::Loaded(layout) => layout,
        Dib::Invalid => return Ok(Step::Done(give_nothing(&mut state.guest, Status::InvalidParameter, out)?)),
        Dib::Unmeasured => return Err(Halt::Refused(Case::from(GdiplusCase::ResourceBitmap))),
    };
    let Layout { format, size, .. } = layout;
    let Some((stride, bytes)) = owned_size(format, size) else { return Err(Halt::Refused(GdiplusCase::HugeImage.into())) };
    let table = state.guest.read_vec(Va::new(start.wrapping_add(layout.table_at)), sake_num::host_len(layout.colors.wrapping_mul(layout.entry)))?;
    let palette = resource_palette(format, &table);
    let plane = Plane { format, width: size.width, height: size.height, stride, scan0: 0 };
    let next = Copying { plane, palette, bits: start.wrapping_add(layout.bits_at), out: out.get() };
    Ok(Step::Ask(ResourceAsk::Pixels(Allocate(vec![bytes])), Next::Copy(next)))
}

/// 資源の画素を確保したブロックに写して、絵を作る。
fn copy(state: State<'_>, next: Copying, reply: Option<Vec<u32>>) -> Result<Step<ResourceAsk, Next>, Halt> {
    let out = Va::new(next.out);
    let step: Step<Allocate, ()> = with_block(state, (reply, HandleOut::narrow(out)), |mut state, block| {
        let len = sake_num::host_len(next.plane.stride.wrapping_mul(next.plane.height));
        let bits = state.guest.read_vec(Va::new(next.bits), len)?;
        state.guest.write(Va::new(block), &bits)?;
        Ok(Step::Done(hold(state, (bottom_up(next.plane, block), next.palette, block), out)?))
    })?;
    match step {
        Step::Done(answer) => Ok(Step::Done(answer)),
        Step::Ask(..) => Err(Halt::Broken(lost())),
    }
}
