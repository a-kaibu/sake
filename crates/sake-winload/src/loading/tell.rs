//! 置いた DLL の数え方と、初めと終わりの知らせ。

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::ledger::releasing::Released;
use sake_save::Save;
use sake_winapi::args::Hinstance;
use sake_winapi::error::WinError;
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Answer, Step};

use super::{Errand, Loading, Next, Turn, datafile, done, leave, refused, state};
use crate::modules::Counting;
use crate::modules::leaving::Leaving;

/// 初めの知らせの途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Attaching {
    /// 読み込んだ DLL の名前。
    pub(super) root: String,
    /// 置いた DLL の名前 (初期化の順)。
    pub(super) placed: Vec<String>,
    /// 次に知らせる DLL の番号。
    pub(super) next: usize,
    /// 読み込み終えたときの最後のエラー (`None` なら変えない)。
    pub(super) left: Option<WinError>,
}

/// 終わりの知らせの途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Detaching {
    /// 外す DLL (知らせる順)。
    dying: Leaving,
    /// 次に知らせる DLL の番号。
    next: usize,
    /// 外し終えたときの答え。
    answer: Answer,
}

/// DllMain の二つ目の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    /// DLL_PROCESS_DETACH。
    Detach,
    /// DLL_PROCESS_ATTACH。
    Attach,
}

impl Reason {
    /// 引数の値。
    const fn value(self) -> u32 {
        match self {
            Reason::Detach => 0,
            Reason::Attach => 1,
        }
    }
}

/// `names` の `next` 番目から後で初期化の関数を持つ最初の DLL の、次の番号と、`reason` で呼ぶ頼み (三つ目の引数は NULL)。
fn notice(loads: &dyn Loading, (names, next): (&[String], usize), reason: Reason) -> Option<(usize, Errand)> {
    let mut at = next;
    while let Some(name) = names.get(at) {
        at = at.saturating_add(1);
        if let Some(module) = loads.placed(name)
            && let Some(target) = module.entry
        {
            let args = vec![Argument::Value(module.base), Argument::Value(reason.value()), Argument::Value(0)];
            return Some((at, Errand::Tell(Invoke { target, args })));
        }
    }
    None
}

/// 置いた DLL に初めを順に知らせる。知らせ終えたら錠を出て基底を返す。
pub(super) fn attach(loads: &mut dyn Loading, attaching: Attaching) -> Turn {
    if let Some((next, tell)) = notice(loads, (&attaching.placed, attaching.next), Reason::Attach) {
        return Ok(Step::Ask(tell, Next::Attaching(Attaching { next, ..attaching })));
    }
    let base = loads.placed(&attaching.root).ok_or(state("読み込んだ DLL が無い"))?.base;
    leave(loads, Answer { error: attaching.left, ..Answer::new(base) })
}

/// 初めの知らせに FALSE を返した読み込みを戻す: 増やした数を戻し、着かなくなった DLL のうち知らせていないものを先に外し、知らせたものには
/// 終わりを知らせて外す。答えは NULL と ERROR_DLL_INIT_FAILED。
pub(super) fn undo(loads: &mut dyn Loading, Attaching { root, mut placed, next, .. }: Attaching) -> Turn {
    let base = loads.placed(&root).ok_or(state("読み込んだ DLL が無い"))?.base;
    placed.truncate(next);
    let (dying, unseen) = loads.release(Hinstance(base))?.told(&placed);
    let detaching = Detaching { dying, next: 0, answer: Answer::fail(WinError::DLL_INIT_FAILED, 0) };
    Ok(Step::Ask(Errand::Remove(unseen), Next::Undo(detaching)))
}

/// 外す DLL に終わりを順に知らせる。知らせ終えたら外す。
pub(super) fn detach(loads: &dyn Loading, detaching: Detaching) -> Step<Errand, Next> {
    match notice(loads, (detaching.dying.names(), detaching.next), Reason::Detach) {
        Some((next, tell)) => Step::Ask(tell, Next::Detaching(Detaching { next, ..detaching })),
        None => Step::Ask(Errand::Remove(detaching.dying.names().to_vec()), Next::Gone(detaching.answer)),
    }
}

/// 読み込んだ DLL `name` をもう一つ数え、その基底を返す。
pub(super) fn again(loads: &mut dyn Loading, name: &str) -> Turn {
    let base = loads.placed(name).ok_or(state("読み込んだ DLL が無い"))?.base;
    loads.count(Hinstance(base), Counting::Added)?;
    leave(loads, Answer::new(base))
}

/// 基底が `base` の DLL を一つ放し、着かなくなった DLL に終わりを知らせて外す。
pub(super) fn release(loads: &mut dyn Loading, base: Hinstance) -> Turn {
    let dying = loads.release(base)?;
    if dying.names().is_empty() {
        return leave(loads, Answer::new(1));
    }
    // Windows の quartz.dll は外れるときに登録していないクラスを消そうとする (guest/loadquartz.golden の free)。
    let mut answer = Answer::new(1);
    for name in dying.names() {
        if loads.table_runtime(name) {
            answer = Answer::fail(WinError::CLASS_DOES_NOT_EXIST, 1);
        }
    }
    Ok(detach(loads, Detaching { dying, next: 0, answer }))
}

/// 読み込んだゲストの DLL のハンドル `base` なら、錠に入って放す。表の DLL なら台帳の数を減らす。
pub(super) fn free(loads: &mut dyn Loading, base: Hinstance) -> Turn {
    if base == loads.exe().base {
        return done(Answer::new(1));
    }
    if let Some(base) = sake_kernel32_core::datafile::base(base.0) {
        return datafile::free(loads, Hinstance(base)).map(Step::Done);
    }
    if loads.placed_at(base).is_some() {
        return Ok(Step::Ask(Errand::Enter, Next::Release(base.0)));
    }
    super::tables::free(loads, base)
}

/// スレッドを終える前に、ハンドル `base` を一つ放す。読み込んでいないハンドルは放さない。
pub(super) fn free_last(loads: &mut dyn Loading, base: Hinstance, code: u32) -> Turn {
    if loads.placed_at(base).is_some() {
        return Ok(Step::Ask(Errand::Enter, Next::Last(base.0, code)));
    }
    Ok(match super::tables::released(loads, base)? {
        Some((stem, Released::Gone { .. })) => Step::Ask(Errand::Unloaded(stem), Next::Leave(code)),
        Some((_, Released::Missing | Released::Held)) | None => exit(code),
    })
}

/// 錠に入ったので、基底が `base` の DLL を一つ放し、スレッドを終える。着かなくなる DLL は、終わりの知らせの順を測っていない。
pub(super) fn release_last(loads: &mut dyn Loading, base: Hinstance, code: u32) -> Turn {
    if !loads.release(base)?.names().is_empty() {
        return Err(refused(Kernel32Case::GuestDllUnloadedByExit));
    }
    loads.leave()?;
    Ok(exit(code))
}

/// スレッドを終える頼み。
pub(super) const fn exit(code: u32) -> Step<Errand, Next> {
    Step::Ask(Errand::Exit(code), Next::Exited)
}
