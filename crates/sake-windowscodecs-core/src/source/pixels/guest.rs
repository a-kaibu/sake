//! ゲストの作った源の上の切り抜き・向きの変換・毎回読むビットマップの CopyPixels。ほかの形は [`direct`] と [`scaled`]。
//! 切り抜きとそのままの向きは源の CopyPixels そのもので、他の向きは大きさを聞いてから [`Plan`] の順に読む。
//!
//! 全て Windows 実機 (guest/wicguest.golden・guest/wicview.golden) で測った。

use sake_core::end::Broken;
use sake_image::{Columns, Format, Size, paste_row};
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Halt, Step};

use super::direct::{self, Shown};
use super::scaled;
use super::{Call, Next, State, Wanted};
use crate::answering::{Stop, given};
use crate::foreign::Turner;
use crate::grid::{Grid, column};
use crate::guestly::{failed, method, size_in, words_at};
use crate::object::Object;
use crate::rect::{Words, clipped, extent};
use crate::refusal::Refusal;
use crate::source::{Buffer, locks};
use crate::turned::{self, Piece, Plan, Slab, Space, Way};

/// IWICBitmapSource の仮想関数の表の番号: GetSize。
const GET_SIZE: u32 = 3;
/// CopyPixels。
const COPY_PIXELS: u32 = 7;

/// 向きの変換が CopyPixels を受けて、源の大きさを待つ間に持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sizing {
    /// 向きの変換。
    pub turner: Turner,
    /// 呼んだ側の矩形の語。
    pub words: [i32; 4],
    /// 呼んだ側の置き場。
    pub out: u32,
    /// 呼んだ側の行の幅。
    pub stride: u32,
}

/// 写しの途中の向きの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Copying {
    /// 源。
    pub source: u32,
    /// 読み方。
    pub plan: Plan,
    /// 呼んだ側の置き場。
    pub out: u32,
    /// 呼んだ側の行の幅。
    pub stride: u32,
    /// 読みの置き場のブロック (直に読むなら 0)。
    pub block: u32,
    /// 読んだ行の数。
    pub done: u32,
}

/// 進む先。
pub(super) type Stepped = Result<Step<Wanted, Next>, Stop>;

/// 源 `source` の `slot` 番目の方法を、this と `args` で呼んで、`next` に続ける。
pub(super) fn called(state: &mut State<'_>, source: u32, slot: u32, args: Vec<Argument>, next: Next) -> Stepped {
    let args = core::iter::once(Argument::Value(source)).chain(args).collect();
    let call = method(&mut state.guest, source, slot, args)?;
    Ok(Step::Ask(Wanted::Call(call), next))
}

/// WICRect の四つの語を置く引数。
pub(super) fn rect_block(words: [u32; 4]) -> Argument {
    Argument::Block(words.iter().flat_map(|word| word.to_le_bytes()).collect())
}

/// 源の CopyPixels を呼び、その答えをそのまま返す。
fn copied_from(state: &mut State<'_>, source: u32, rect: [u32; 4], (stride, size, out): (u32, u32, u32)) -> Stepped {
    let args = vec![rect_block(rect), Argument::Value(stride), Argument::Value(size), Argument::Value(out)];
    called(state, source, COPY_PIXELS, args, Next::Passed)
}

/// ゲストの作った源の上の物なら、CopyPixels を始める。他の物なら `None`。
pub(super) fn started(state: &mut State<'_>, call: Call) -> Result<Option<Step<Wanted, Next>>, Stop> {
    let Call { this, rect, stride, size, out } = call;
    let step = match state.objects.kind_ref(this) {
        Some(Object::GuestClipper(clipper)) => {
            let (source, cut) = (clipper.source, clipper.rect);
            let words = asked_words(state, rect, cut.size)?;
            let part = clipped(words, cut.size)?;
            given(out.get())?;
            let part = cut.part(part).ok_or(Refusal::InvalidArgument)?;
            copied_from(state, source, [part.x, part.y, part.size.width, part.size.height], (stride, size, out.get()))?
        }
        Some(Object::GuestTurner(turner)) => {
            let turner = *turner;
            let words = asked_words(state, rect, turner.size)?;
            let extent = extent(words)?;
            given(out.get())?;
            turned::holds(turner.format, extent, Space { stride, size })?;
            if turner.turn.keeps() {
                copied_from(state, turner.source, words.map(i32::cast_unsigned), (stride, size, out.get()))?
            } else {
                let blocks = vec![Argument::Block(vec![0; 4]), Argument::Block(vec![0; 4])];
                called(state, turner.source, GET_SIZE, blocks, Next::Sized(Sizing { turner, words, out: out.get(), stride }))?
            }
        }
        // 毎回読むビットマップは、呼んだ側の引数のまま源を呼ぶ。据え付けの間も断らない。
        Some(Object::Bitmap(bitmap)) => match bitmap.guest() {
            Some(source) => {
                let args = [rect.get(), stride, size, out.get()].map(Argument::Value).to_vec();
                called(state, source, COPY_PIXELS, args, Next::Passed)?
            }
            None => return Ok(None),
        },
        Some(Object::GuestDirect(direct) | Object::GuestDirectScaler(direct)) => {
            let shown = Shown { direct: *direct, rect: rect.get(), stride, bytes: size, out: out.get() };
            direct::started(state, shown)?
        }
        Some(Object::GuestScaler(_)) => scaled::started(state, scaled::Asked { this, rect, buffer: Buffer { stride, size }, out: out.get() })?,
        _ => return Ok(None),
    };
    Ok(Some(step))
}

/// 呼んだ側の矩形の語。NULL なら大きさ `whole` の全体。
fn asked_words(state: &mut State<'_>, rect: Va, whole: Size) -> Result<Words, Stop> {
    if rect.get() == 0 {
        return Ok([0, 0, whole.width.cast_signed(), whole.height.cast_signed()]);
    }
    Ok(words_at(&mut state.guest, rect)?)
}

/// 源の大きさを聞いた後: 読み方を決めて、読みの置き場を頼む。
pub(super) fn sized(state: &mut State<'_>, sizing: Sizing, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(Step::Done(Answer::new(returned.value)));
    }
    let Sizing { turner, words, out, stride } = sizing;
    let mut plan = Plan::new(turner.turn, turner.format, words, size_in(returned)?);
    // 縦横を入れ替える向きは、WIC のビットマップなら源の矩形を一度に読む。
    if plan.way != Way::InPlace && locks(state.objects, turner.source) {
        plan.way = Way::Whole;
    }
    let (_, size) = plan.room()?;
    let copying = Copying { source: turner.source, plan, out, stride, block: 0, done: 0 };
    if plan.way == Way::InPlace {
        return read(state, copying);
    }
    Ok(Step::Ask(Wanted::Alloc(size), Next::Allocated(copying)))
}

/// 読みの置き場を取った後。
pub(super) fn allocated(state: &mut State<'_>, copying: Copying, block: Option<u32>) -> Stepped {
    let block = block.ok_or(Refusal::OutOfMemory)?;
    read(state, Copying { block, ..copying })
}

/// 次の読み。読み終えていれば置き場を返して S_OK。
pub(super) fn read(state: &mut State<'_>, copying: Copying) -> Stepped {
    let Copying { source, plan, out, stride, block, done } = copying;
    let Some(piece) = plan.piece(done)? else { return Ok(freed(block, 0)) };
    let Piece { rect, .. } = piece;
    let (stride, size, to) = if plan.way == Way::InPlace {
        let row = u32::try_from(plan.format.row_bytes(rect.size.width)).map_err(|_| Refusal::ValueOverflow)?;
        (stride, row, Grid { at: out, stride }.row(plan.lands(Slab { done, rows: 1 })))
    } else {
        (piece.stride, piece.size, block)
    };
    let args = vec![rect_block([rect.x, rect.y, rect.size.width, rect.size.height]), Argument::Value(stride), Argument::Value(size), Argument::Value(to)];
    called(state, source, COPY_PIXELS, args, Next::Read(copying))
}

/// 読みの置き場を返して、`value` を答える。
const fn freed(block: u32, value: u32) -> Step<Wanted, Next> {
    if block == 0 { Step::Done(Answer::new(value)) } else { Step::Ask(Wanted::Free(block), Next::Freed(value)) }
}

/// 源の行を読んで戻った後: 源の失敗はそのまま返し、それまでに写した行は残る。
pub(super) const fn read_back(copying: Copying, returned: &Returned) -> Stepped {
    if failed(returned.value) {
        return Ok(freed(copying.block, returned.value));
    }
    Ok(Step::Ask(Wanted::Turn(copying), Next::Turned(copying)))
}

/// 読んだ行を写した後: 次を読む。
pub(super) fn turned_next(state: &mut State<'_>, copying: Copying) -> Stepped {
    let piece = copying.plan.piece(copying.done)?.ok_or(Halt::Broken(Broken::State("向きの変換の読み")))?;
    read(state, Copying { done: copying.plan.after(copying.done, piece), ..copying })
}

/// 詰めた一行のバイト数。
///
/// # Errors
///
/// 番目に収まらなければ VALUEOVERFLOW。
///
/// # 契約
/// - 後: 詰めた一行のバイト数 @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::pixels::tests::a_row_is_rounded_up_to_bytes)
pub fn row_len(format: Format, width: u32) -> Result<usize, Refusal> {
    usize::try_from(format.row_bytes(width)).map_err(|_| Refusal::ValueOverflow)
}

/// 読んだ行を向きを変えて呼んだ側の置き場へ写す。
///
/// # Errors
///
/// 置き場を読み書きできなければ access violation。
///
/// # 契約
/// - 後: 矩形の画素だけが変わる @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::pixels::tests::turned_rows_change_only_their_pixels)
pub fn turned_out(guest: &mut Guest<'_>, copying: Copying) -> Result<(), Halt> {
    match written(guest, copying) {
        Ok(()) => Ok(()),
        Err(Stop::Halted(halt)) => Err(halt),
        Err(Stop::Refused(_)) => Err(Halt::Broken(Broken::State("向きを変える読みの大きさ"))),
    }
}

/// [`turned_out`] の中身。
fn written(guest: &mut Guest<'_>, copying: Copying) -> Result<(), Stop> {
    let Copying { plan, out, stride, block, done, .. } = copying;
    let Plan { turn, format, .. } = plan;
    let piece = plan.piece(done)?.ok_or(Halt::Broken(Broken::State("向きの変換の読み")))?;
    let Size { width, height } = piece.rect.size;
    let row = row_len(format, width)?;
    if plan.way == Way::InPlace {
        if !turn.across() {
            return Ok(());
        }
        let at = Va::new(Grid { at: out, stride }.row(plan.lands(Slab { done, rows: 1 })));
        let line = guest.read_vec(at, row)?;
        // 行はバイトごとに書く (1 画素が 1 バイトより小さい形式の端数のビットは 0 になる)。
        guest.write(at, &turn.pixels(format, Size { width, height: 1 }, &line))?;
        return Ok(());
    }
    let mut packed = Vec::new();
    let pieces = Grid { at: block, stride: piece.stride };
    for y in 0..height {
        packed.extend(guest.read_vec(Va::new(pieces.row(y)), row)?);
    }
    let turned = turn.pixels(format, piece.rect.size, &packed);
    // 回した後は、幅が読んだ行の数、高さが読んだ幅。
    let wide = height;
    if wide == 0 {
        return Ok(());
    }
    let x = plan.lands(Slab { done, rows: height });
    for (line, y) in turned.chunks(row_len(format, wide)?.max(1)).zip(0_u32..) {
        put(guest, format, Grid { at: out, stride }.row(y), (x, wide), line)?;
    }
    Ok(())
}

/// 詰めた行 `line` の `width` 画素を、番地 `at` の行の `x` 番目の画素から書く。ほかの画素のビットは変えない。
fn put(guest: &mut Guest<'_>, format: Format, at: u32, (x, width): (u32, u32), line: &[u8]) -> Result<(), Stop> {
    // 画素の始まりのバイトから、終わりの画素を含むバイトまで。
    let found = column(format, x);
    let skip = u32::try_from(found.byte).map_err(|_| Refusal::ValueOverflow)?;
    let at = Va::new(Grid { at, stride: 0 }.shifted(skip).at);
    let mut target = guest.read_vec(at, row_len(format, found.span(width))?)?;
    paste_row(format, line, Columns { x: found.inner, width }, &mut target).ok_or(Halt::Broken(Broken::State("向きを変えた行")))?;
    Ok(guest.write(at, &target)?)
}
