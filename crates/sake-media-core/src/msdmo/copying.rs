//! 型を写すことと、新しい型を作ること。

use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{MediaTypeAt, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::shape::{HEAD, Type};
use super::{E_POINTER, S_OK, blocks, disown, format_of, no_memory, point};

/// 写す書式のバイト数。
///
/// # 契約
/// - 後: 大きさか番地が 0 なら 0、他は大きさ @kani(dmo_copied_format)
pub(super) const fn copied([size, format]: [u32; 2]) -> u32 {
    if format == 0 { 0 } else { size }
}

/// 写す元の書式。
#[derive(Clone, Copy, Debug, Save)]
pub struct Source {
    /// 写す元の型の番地。
    from: u32,
    /// 写す書式のバイト数。
    size: u32,
    /// 写す元の書式の番地。
    format: u32,
}

impl Source {
    /// 型 `from` の書式を読む。
    fn read(guest: &mut Guest<'_>, from: Type) -> Result<Self, Halt> {
        let [size, format] = format_of(guest, from)?;
        Ok(Self { from: from.at, size: copied([size, format]), format })
    }

    /// 型 `to` を、書式のブロック `made` (書式が無ければ 0) を持つ写しにする。
    fn fill(self, guest: &mut Guest<'_>, to: Type, made: u32) -> Result<(), Halt> {
        point(guest, to, self.size, made)?;
        let head = guest.read_vec(Va::new(self.from), sake_num::host_len(HEAD))?;
        guest.write(Va::new(to.at), &head)?;
        if self.size != 0 {
            let bytes = guest.read_vec(Va::new(self.format), sake_num::host_len(self.size))?;
            guest.write(Va::new(made), &bytes)?;
        }
        Ok(())
    }
}

/// [`CopyMediaType`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Copying {
    /// 写す先。
    to: Type,
    /// 写す元。
    source: Source,
}

/// `MoCopyMediaType(写す先, 写す元)`。
///
/// # 契約
/// - 後: NULL の型は E_POINTER。他は前の 15 語と書式の中身が同じで `pUnk` が NULL の型にする。書式が取れなければ前の 15 語を変えず E_OUTOFMEMORY @test(prop_a_copy_has_the_same_head_and_format) @test(sake::guests mediatype::the_default_host_matches_windows)
pub struct CopyMediaType;

impl Operation for CopyMediaType {
    type Args = (MediaTypeAt, MediaTypeAt);
    type State<'a> = Guest<'a>;
    type Ask = Allocate;
    type Next = Copying;

    fn start(mut guest: Guest<'_>, (to, from): (MediaTypeAt, MediaTypeAt)) -> Result<Step<Allocate, Copying>, Halt> {
        let (to, from) = (Type::of(to), Type::of(from));
        if to.at == 0 || from.at == 0 {
            return Ok(Step::Done(Answer::new(E_POINTER)));
        }
        let source = Source::read(&mut guest, Type { at: from.at, width: to.width })?;
        disown(&mut guest, to)?;
        if source.size == 0 {
            source.fill(&mut guest, to, 0)?;
            return Ok(Step::Done(Answer::new(S_OK)));
        }
        Ok(Step::Ask(Allocate(vec![source.size]), Copying { to, source }))
    }

    fn resume(mut guest: Guest<'_>, next: Copying, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Copying>, Halt> {
        let Some(reply) = reply else { return Ok(Step::Done(no_memory())) };
        let [made] = blocks(reply)?;
        next.source.fill(&mut guest, next.to, made)?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// 取る型と書式のブロックの大きさ。
fn sizes(made: Type, format: u32) -> Vec<u32> {
    let bytes = made.fields().bytes;
    if format == 0 { vec![bytes] } else { vec![bytes, format] }
}

/// 取ったブロックを、型と書式 (無ければ 0) にする。
fn typed(reply: Vec<u32>, format: u32) -> Result<(u32, u32), Halt> {
    if format == 0 {
        let [made] = blocks(reply)?;
        Ok((made, 0))
    } else {
        let [made, block] = blocks(reply)?;
        Ok((made, block))
    }
}

/// [`CreateMediaType`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Creating {
    /// 型の番地の出力先。
    out: WordOut,
    /// 書式の大きさ。
    size: u32,
}

/// `MoCreateMediaType(型の番地の出力先, 書式の大きさ)`。
///
/// # 契約
/// - 後: NULL の出力先は E_POINTER。他は新しい型の番地を出力先へ書いて S_OK。取れなければ出力先は NULL で E_OUTOFMEMORY @test(prop_a_created_type_has_its_format) @test(sake::guests mediatype::the_default_host_matches_windows)
pub struct CreateMediaType;

impl Operation for CreateMediaType {
    type Args = (WordOut, DataLength);
    type State<'a> = Guest<'a>;
    type Ask = Allocate;
    type Next = Creating;

    fn start(mut guest: Guest<'_>, (out, size): (WordOut, DataLength)) -> Result<Step<Allocate, Creating>, Halt> {
        let size = size.0;
        if out.at().get() == 0 {
            return Ok(Step::Done(Answer::new(E_POINTER)));
        }
        guest.write(out.at(), &out.encoded(0))?;
        let shape = Type { at: 0, width: out.width() };
        Ok(Step::Ask(Allocate(sizes(shape, size)), Creating { out, size }))
    }

    fn resume(mut guest: Guest<'_>, next: Creating, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Creating>, Halt> {
        let Some(reply) = reply else { return Ok(Step::Done(no_memory())) };
        let (at, block) = typed(reply, next.size)?;
        let made = Type { at, width: next.out.width() };
        disown(&mut guest, made)?;
        point(&mut guest, made, next.size, block)?;
        guest.write(next.out.at(), &next.out.encoded(at))?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// [`DuplicateMediaType`] の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Duplicating {
    /// 型の番地の出力先。
    out: WordOut,
    /// 写す元。
    source: Source,
}

/// `MoDuplicateMediaType(型の番地の出力先, 写す元)`。
///
/// # 契約
/// - 後: NULL の引数は E_POINTER で出力先を変えない。他は写す元の写しを新しい型に作り、番地を出力先へ書いて S_OK。取れなければ出力先は NULL で E_OUTOFMEMORY @test(prop_a_copy_has_the_same_head_and_format) @test(sake::guests mediatype::the_default_host_matches_windows)
pub struct DuplicateMediaType;

impl Operation for DuplicateMediaType {
    type Args = (WordOut, MediaTypeAt);
    type State<'a> = Guest<'a>;
    type Ask = Allocate;
    type Next = Duplicating;

    fn start(mut guest: Guest<'_>, (out, from): (WordOut, MediaTypeAt)) -> Result<Step<Allocate, Duplicating>, Halt> {
        let from = Type::of(from);
        if out.at().get() == 0 || from.at == 0 {
            return Ok(Step::Done(Answer::new(E_POINTER)));
        }
        guest.write(out.at(), &out.encoded(0))?;
        let source = Source::read(&mut guest, Type { at: from.at, width: out.width() })?;
        let shape = Type { at: 0, width: out.width() };
        Ok(Step::Ask(Allocate(sizes(shape, source.size)), Duplicating { out, source }))
    }

    fn resume(mut guest: Guest<'_>, next: Duplicating, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Duplicating>, Halt> {
        let Some(reply) = reply else { return Ok(Step::Done(no_memory())) };
        let (at, block) = typed(reply, next.source.size)?;
        let made = Type { at, width: next.out.width() };
        disown(&mut guest, made)?;
        next.source.fill(&mut guest, made, block)?;
        guest.write(next.out.at(), &next.out.encoded(at))?;
        Ok(Step::Done(Answer::new(S_OK)))
    }
}
