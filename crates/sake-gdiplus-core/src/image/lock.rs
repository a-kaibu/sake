//! 絵の画素をゲストに貸し出す GdipBitmapLockBits と、返す GdipBitmapUnlockBits。
//!
//! 頼まれた色の並びが絵と同じなら画素の番地をそのまま渡し、違えば確保したブロックか呼び元の置き場所との間で変換する。返すときの幅・
//! 色の並び・番地は、高さと左上の他は貸したときの記録でなく、呼び元の渡す記述から読む (guest/gdiplock.golden)。

#[cfg(kani)]
mod proofs;

use sake_gdiplus_rules::lock;
use sake_gdiplus_rules::pixel::convert::Way;
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_gdiplus_rules::pixel::plane::{Plane, packed_size};
use sake_gdiplus_rules::status::Status;
use sake_geom::Size;
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::{Flags, GpImage, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::image::calls::State;
use crate::image::leave::{Discard, lost};
use crate::image::sheets::Loan;
use crate::image::sole::{Job, Waiting, begin, finish, place};
use crate::image::turn::{Side, turn_area};
use crate::objects::{answer, held};

/// 読むための貸し出し (ImageLockModeRead)。
const READ: u32 = 1;
/// 書くための貸し出し (ImageLockModeWrite)。
const WRITE: u32 = 2;

/// 貸し出しの印 `flags` が、書くための貸し出しか。
pub(crate) const fn writing(flags: u32) -> bool {
    flags & WRITE != 0
}

/// 呼び元の置き場所を使う貸し出し (ImageLockModeUserInputBuf)。
const MINE: u32 = 4;
/// 貸し出しの印の最大。これより上のビットは拒む。
const MOST_FLAGS: u32 = 0xffff;
/// 記述の終わりの語の、GDI+ がブロックを確保した印。
const MADE: u32 = 0x1_0000;

/// ゲストに渡す記述 (`BitmapData`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Lent {
    /// 幅。
    width: u32,
    /// 高さ。
    height: u32,
    /// 行の幅。
    stride: u32,
    /// 色の並びの番号。
    format: u32,
    /// 始めの行の番地。
    scan0: u32,
    /// 貸し出しの印と [`MADE`]。
    kept: u32,
}

impl Lent {
    /// ゲストのメモリの語の並びから。
    const fn of([width, height, stride, format, scan0, kept]: [u32; 6]) -> Lent {
        Lent { width, height, stride, format, scan0, kept }
    }

    /// ゲストのメモリの語の並び。
    const fn words(self) -> [u32; 6] {
        [self.width, self.height, self.stride, self.format, self.scan0, self.kept]
    }

    /// 記述の画素を、並び `format` とみなした片側。番号の色は並びの初めのパレットで決まる。
    fn side(self, format: PixelFormat) -> Side {
        let plane = Plane { format, width: self.width, height: self.height, stride: self.stride, scan0: self.scan0 };
        Side { plane, corner: sake_geom::Point { x: 0, y: 0 }, palette: Palette::of(format) }
    }
}

/// 確保を待つ貸し出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Blocking {
    /// 画素の番号。
    key: u32,
    /// 貸し出す長方形。
    loan: Loan,
    /// ゲストに渡す記述 (番地はまだ無い)。
    lent: Lent,
    /// 記述の番地。
    out: u32,
}

/// 幅と高さが正で、`plane` に収まる長方形 `words` (左, 上, 幅, 高さ) の、貸し出しと幅。
///
/// # 契約
/// - 拒む: 長方形の値が負か、大きさが 0 か、画素の外に出れば `None`
/// - 後: 左上・高さと、幅。長方形は画素の中にある @kani(gdiplus_texture_parts) @test(sake_gdiplus_core::image::calls::tests::lock::a_lock_hands_out_the_pixels)
#[must_use]
pub fn inside(plane: &Plane, words: [u32; 4]) -> Option<(Loan, u32)> {
    let [x, y, width, height] = words;
    lock::lendable(words, Size { width: plane.width, height: plane.height }).then_some((Loan { x, y, height }, width))
}

/// `plane` の全体。高さは、行の幅との積が 31 ビットに収まる最大で止める。
fn whole_area(plane: &Plane) -> (Loan, u32) {
    (Loan { x: 0, y: 0, height: lock::whole_height(Size { width: plane.width, height: plane.height }, plane.stride) }, plane.width)
}

/// 記述 `lent` を `out` へ書いて `status` を返す。
fn give_lent(state: &mut State<'_>, status: Status, (lent, out): (Lent, Va)) -> Result<Answer, Halt> {
    let words = lent.words().map(u32::to_le_bytes);
    state.guest.write(out, words.as_flattened())?;
    Ok(answer(status))
}

/// 画素の番号 `key` を貸し出す。分け合う画素は、呼ぶ前に分けておく。
///
/// # 契約
/// - 拒む: 触れられなければ access violation
/// - 後: [`LockBits`] の答え。ブロックが要れば確保を頼む @test(sake_gdiplus_core::image::calls::tests::lock::a_lock_hands_out_the_pixels)
pub(crate) fn lend(mut state: State<'_>, key: u32, (rect, flags, code, out): (u32, u32, u32, u32)) -> Result<Step<Allocate, Waiting>, Halt> {
    let out = Va::new(out);
    let Some(sheet) = state.sheets.held.get(&key) else { return Err(Halt::Broken(lost())) };
    if sheet.loan.is_some() {
        return Ok(Step::Done(answer(sheet.busy)));
    }
    let (plane, palette) = (sheet.plane, sheet.palette.clone());
    let area = if rect == 0 { Some(whole_area(&plane)) } else { inside(&plane, state.guest.words::<4>(Va::new(rect))?) };
    let format = PixelFormat::of(code).filter(|format| format.lends() || (*format == plane.format && format.has_size()));
    let (Some((loan, width)), Some(format), true) = (area, format, flags <= MOST_FLAGS) else { return Ok(Step::Done(answer(Status::InvalidParameter))) };
    let height = loan.height;
    let mut lent = Lent { width, height, format: code, kept: flags, ..Lent::of(state.guest.words::<6>(out)?) };
    let (_, before) = plane.byte_of(sake_geom::Point { x: loan.x, y: loan.y });
    if flags & MINE == 0 {
        if format == plane.format && before == 0 {
            lend_to(&mut state, key, loan)?;
            let lent = Lent { stride: plane.stride, scan0: place(&plane, loan.x, loan.y).get(), ..lent };
            return Ok(Step::Done(give_lent(&mut state, Status::Ok, (lent, out))?));
        }
        let Some((stride, size)) = packed_size(format, Size { width, height }) else { return Ok(Step::Done(give_lent(&mut state, Status::ValueOverflow, (lent, out))?)) };
        lent = Lent { stride, kept: flags | MADE, ..lent };
        return Ok(Step::Ask(Allocate(vec![size]), Waiting::Block(Blocking { key, loan, lent, out: out.get() })));
    }
    fill(state, key, (loan, lent, format, out), palette)
}

/// 画素の番号 `key` を `loan` で貸し出していることにする。
fn lend_to(state: &mut State<'_>, key: u32, loan: Loan) -> Result<(), Halt> {
    let Some(sheet) = state.sheets.held.get_mut(&key) else { return Err(Halt::Broken(lost())) };
    sheet.loan = Some(loan);
    Ok(())
}

/// 読む貸し出しなら画素を変換して埋めてから貸し出し、記述を書く。
fn fill(mut state: State<'_>, key: u32, (loan, lent, format, out): (Loan, Lent, PixelFormat, Va), palette: Palette) -> Result<Step<Allocate, Waiting>, Halt> {
    let Some(sheet) = state.sheets.held.get(&key) else { return Err(Halt::Broken(lost())) };
    let plane = sheet.plane;
    if lent.kept & READ != 0 {
        let from = Side { plane, corner: sake_geom::Point { x: loan.x, y: loan.y }, palette };
        if !turn_area(&mut state.guest, Way::Read, (&from, &lent.side(format)), Size { width: lent.width, height: loan.height })? {
            return Ok(Step::Done(give_lent(&mut state, Status::InvalidParameter, (lent, out))?));
        }
    }
    lend_to(&mut state, key, loan)?;
    Ok(Step::Done(give_lent(&mut state, Status::Ok, (lent, out))?))
}

/// 確保したブロックへ画素を写して貸し出す。
///
/// # 契約
/// - 後: 確保できなければ記述を書いて OutOfMemory で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY @test(sake_gdiplus_core::image::calls::tests::lock::a_lock_hands_out_the_pixels)
pub(crate) fn blocked(mut state: State<'_>, next: Blocking, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Waiting>, Halt> {
    let out = Va::new(next.out);
    let Some(block) = reply.and_then(|blocks| blocks.first().copied()) else {
        give_lent(&mut state, Status::OutOfMemory, (next.lent, out))?;
        return Ok(Step::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, Status::OutOfMemory.code())));
    };
    state.pixels.insert(block);
    let lent = Lent { scan0: block, ..next.lent };
    let Some(format) = PixelFormat::of(lent.format) else { return Err(Halt::Broken(lost())) };
    let Some(sheet) = state.sheets.held.get(&next.key) else { return Err(Halt::Broken(lost())) };
    let palette = sheet.palette.clone();
    fill(state, next.key, (next.loan, lent, format, out), palette)
}

/// `GdipBitmapLockBits(絵, 長方形, 印, 色の並び, 記述)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、呼び元の画素が大き過ぎる写しは `HugeImage`、触れられなければ access violation
/// - 後: 絵か記述が NULL なら InvalidParameter。他は、拒むときも先に画素を分け、貸し出していれば WrongState (か Win32Error)、長方形が正しくないか、印が [`MOST_FLAGS`] を超えるか、絵と違う四色か GDI+ に無い並びなら InvalidParameter で記述に触れない。絵と同じ並びで、バイトの境から始まり、呼び元の置き場所を使わないなら、画素の番地と行の幅を渡す。他は呼び元の置き場所か確保したブロックを渡し、読む貸し出しなら変換して埋める (変換の無い並びなら、記述を書いた後に InvalidParameter で、貸し出さない)。ブロックの大きさが 31 ビットに収まらなければ ValueOverflow、確保できなければ OutOfMemory で、行の幅と番地には触れない @test(sake_gdiplus_core::image::calls::tests::lock::a_lock_hands_out_the_pixels)
pub struct LockBits;

impl Operation for LockBits {
    type Args = (GpImage, Va, Flags, Number, Va);
    type State<'a> = State<'a>;
    type Ask = Allocate;
    type Next = Waiting;

    fn start(state: State<'_>, (image, rect, flags, code, out): Self::Args) -> Result<Step<Allocate, Waiting>, Halt> {
        if out.get() == 0 {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        begin(state, image.0, Job::Lock { rect: rect.get(), flags: flags.0, code: code.0, out: out.get() })
    }

    fn resume(state: State<'_>, next: Waiting, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Waiting>, Halt> {
        finish(state, next, reply)
    }
}

/// 記述 `lent` の画素を、番号 `key` の画素の `loan` から書き戻す。
fn write_back(state: &mut State<'_>, key: u32, (loan, lent): (Loan, Lent)) -> Result<Status, Halt> {
    let Some(format) = PixelFormat::of(lent.format) else { return Err(Halt::Refused(GdiplusCase::UnknownReturn.into())) };
    let Some(sheet) = state.sheets.held.get(&key) else { return Err(Halt::Broken(lost())) };
    let to = Side { plane: sheet.plane, corner: sake_geom::Point { x: loan.x, y: loan.y }, palette: sheet.palette.clone() };
    if !lock::ends_inside([loan.x, loan.y, lent.width, loan.height], Size { width: to.plane.width, height: to.plane.height }) {
        return Err(Halt::Refused(GdiplusCase::ReturnOutside.into()));
    }
    Ok(if turn_area(&mut state.guest, Way::Write, (&lent.side(format), &to), Size { width: lent.width, height: loan.height })? { Status::Ok } else { Status::InvalidParameter })
}

/// 画素の番号 `key` の貸し出し。貸し出していなければ、貸し出している間の答えを Win32Error にする。
fn lent_loan(state: &mut State<'_>, key: u32) -> Result<Option<Loan>, Halt> {
    let Some(sheet) = state.sheets.held.get_mut(&key) else { return Err(Halt::Broken(lost())) };
    if sheet.loan.is_none() {
        sheet.busy = Status::Win32Error;
    }
    Ok(sheet.loan)
}

/// ブロックを返した後に答える状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Returning(pub Status);

/// `GdipBitmapUnlockBits(絵, 記述)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、記述の印に [`MADE`] があって番地が貸し出したブロックでなければ `UnknownReturn`、記述の並びが GDI+ に無ければ `UnknownReturn`、記述の幅が絵の外に出れば `ReturnOutside`、触れられなければ access violation
/// - 後: 絵か記述が NULL なら InvalidParameter。貸し出していなければ Win32Error で、その画素の貸し出している間の答えも Win32Error になる。他は貸し出しを終え、記述の印に書く印と、[`MADE`] か [`MINE`] があれば記述の幅と貸したときの高さの分だけ変換して書いて Ok (変換の無い並びなら何も書かずに InvalidParameter)、無ければ書かずに Ok。[`MADE`] があればブロックを返す。分け合う写しからも返せる @test(sake_gdiplus_core::image::calls::tests::lock::an_unlock_writes_the_block_back)
pub struct UnlockBits;

impl Operation for UnlockBits {
    type Args = (GpImage, Va);
    type State<'a> = State<'a>;
    type Ask = Discard;
    type Next = Returning;

    fn start(mut state: State<'_>, (image, data): Self::Args) -> Result<Step<Discard, Returning>, Halt> {
        if data.get() == 0 {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        let key = match held(state.images, image.0)? {
            Ok(found) => found.sheet,
            Err(status) => return Ok(Step::Done(answer(status))),
        };
        let Some(loan) = lent_loan(&mut state, key)? else { return Ok(Step::Done(answer(Status::Win32Error))) };
        let lent = Lent::of(state.guest.words::<6>(data)?);
        let made = lent.kept & MADE != 0;
        if made && !state.pixels.contains(&lent.scan0) {
            return Err(Halt::Refused(GdiplusCase::UnknownReturn.into()));
        }
        if let Some(sheet) = state.sheets.held.get_mut(&key) {
            sheet.loan = None;
        }
        let apart = lent.kept & (MADE | MINE) != 0;
        let status = if apart && lent.kept & WRITE != 0 { write_back(&mut state, key, (loan, lent))? } else { Status::Ok };
        if made {
            state.pixels.remove(&lent.scan0);
            return Ok(Step::Ask(Discard { block: Some(lent.scan0), source: None }, Returning(status)));
        }
        Ok(Step::Done(answer(status)))
    }

    fn resume(_: State<'_>, next: Returning, (): ()) -> Result<Step<Discard, Returning>, Halt> {
        Ok(Step::Done(answer(next.0)))
    }
}

