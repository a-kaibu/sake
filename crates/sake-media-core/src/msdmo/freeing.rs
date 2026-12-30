//! 型と書式を放すこと。

use sake_save::Save;
use sake_winapi::alloc::Release;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use sake_winapi::portable::MediaTypeAt;

use super::shape::Type;
use super::{E_POINTER, MsdmoCase, S_OK, disown, format_of};

/// 放す途中。
#[derive(Clone, Copy, Debug, Save)]
pub enum Releasing {
    /// 型 `at` の書式を放した。
    Format {
        /// 型。
        at: Type,
    },
    /// 型を放した。
    Type,
}

/// ブロックが返せたか。
fn returned(freed: bool) -> Result<(), Halt> {
    if freed { Ok(()) } else { Err(Halt::Refused(MsdmoCase::FormatNotAllocated.into())) }
}

/// 放し始めの一手。
enum Begun {
    /// NULL の型。
    Null,
    /// 書式のブロックを放すのを頼む。
    Ask(Release, Releasing),
    /// 書式が無く、欄を消した型。
    Bare(Type),
}

/// 型 `at` を読み、書式があればそれを放すのを頼み、無ければ欄を消す。
fn begin(guest: &mut Guest<'_>, at: MediaTypeAt) -> Result<Begun, Halt> {
    let at = Type::of(at);
    if at.at == 0 {
        return Ok(Begun::Null);
    }
    let [_, format] = format_of(guest, at)?;
    if format != 0 {
        return Ok(Begun::Ask(Release { block: format }, Releasing::Format { at }));
    }
    disown(guest, at)?;
    Ok(Begun::Bare(at))
}

/// `MoFreeMediaType(型)`。
///
/// # 契約
/// - 拒む: 割り当てたブロックでない書式
/// - 後: NULL の型は E_POINTER。他は書式のブロックを返し、`pUnk` と書式の番地を NULL にする。書式の大きさは変えない @test(prop_freeing_releases_the_format_then_the_type) @test(sake::guests mediatype::the_default_host_matches_windows)
pub struct FreeMediaType;

impl Operation for FreeMediaType {
    type Args = (MediaTypeAt,);
    type State<'a> = Guest<'a>;
    type Ask = Release;
    type Next = Releasing;

    fn start(mut guest: Guest<'_>, (at,): (MediaTypeAt,)) -> Result<Step<Release, Releasing>, Halt> {
        Ok(match begin(&mut guest, at)? {
            Begun::Null => Step::Done(Answer::new(E_POINTER)),
            Begun::Ask(release, next) => Step::Ask(release, next),
            Begun::Bare(_) => Step::Done(Answer::new(S_OK)),
        })
    }

    fn resume(mut guest: Guest<'_>, next: Releasing, freed: bool) -> Result<Step<Release, Releasing>, Halt> {
        returned(freed)?;
        if let Releasing::Format { at } = next {
            disown(&mut guest, at)?;
        }
        Ok(Step::Done(Answer::new(S_OK)))
    }
}

/// `MoDeleteMediaType(型)`。
///
/// # 契約
/// - 拒む: 割り当てたブロックでない書式か型
/// - 後: NULL の型は E_POINTER。他は書式を放して型も返す @test(prop_freeing_releases_the_format_then_the_type) @test(sake::guests mediatype::the_default_host_matches_windows)
pub struct DeleteMediaType;

impl Operation for DeleteMediaType {
    type Args = (MediaTypeAt,);
    type State<'a> = Guest<'a>;
    type Ask = Release;
    type Next = Releasing;

    fn start(mut guest: Guest<'_>, (at,): (MediaTypeAt,)) -> Result<Step<Release, Releasing>, Halt> {
        Ok(match begin(&mut guest, at)? {
            Begun::Null => Step::Done(Answer::new(E_POINTER)),
            Begun::Ask(release, next) => Step::Ask(release, next),
            Begun::Bare(made) => Step::Ask(Release { block: made.at }, Releasing::Type),
        })
    }

    fn resume(mut guest: Guest<'_>, next: Releasing, freed: bool) -> Result<Step<Release, Releasing>, Halt> {
        returned(freed)?;
        match next {
            Releasing::Format { at } => {
                disown(&mut guest, at)?;
                Ok(Step::Ask(Release { block: at.at }, Releasing::Type))
            }
            Releasing::Type => Ok(Step::Done(Answer::new(S_OK))),
        }
    }
}
