//! ディレクトリの変化の通知 (kernel32 の `FindFirstChangeNotificationA`・`FindNextChangeNotification`・
//! `FindCloseChangeNotification`) と、記憶域を変える API の起こす変化。
//!
//! どの操作がどの種類の変化を何回起こすかは Windows 実機 (guest/chgkinds.golden) で測った。記憶域の名前か中身を変える
//! handler は、変えた後で [`created`]・[`removed`]・[`renamed`]・[`copied`]・[`written`]・[`changed`] のどれかを呼ぶ
//!。見張る表と、合図の後の変化の溜め方は [`crate::svc::watches`]。

pub use sake_kernel32_core::handles::ChangeWatch;
use kome::SignalOp;

use crate::end::End;
use crate::host::FoldedPath;
use crate::svc::files::Written;
use crate::svc::watches::{Kinds, Raised};
pub use sake_winfiles::watches::emptied;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::look::Kind;
use crate::win::{Core, Env};

/// 通知の合図 `signals` を、それぞれを作ったプロセスの保持で全部立てる。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 全ての合図の数が 1 @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 途中まで立てて止まる
fn raise(env: &mut Env<'_>, signals: Vec<Raised>) -> Result<(), End> {
    for Raised { owner, signal } in signals {
        env.kernel.signal(owner, signal, SignalOp::Set(1))?;
    }
    Ok(())
}

/// 道筋 `path` に種類 `kinds` の変化が一つ起きたことを、見張る通知へ伝える。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 変化を待つ通知が合図される。`kinds` が空なら何もしない @test(sake::guests chgkinds::the_default_host_matches_windows)
pub fn changed(core: &mut Core, env: &mut Env<'_>, path: &FoldedPath, kinds: Kinds) -> Result<(), End> {
    let signals = core.watches.note(path, kinds);
    raise(env, signals)
}

/// ディレクトリの中に名前 `path` が増えた (種類 `name` に、同時に変わったもの `also` を足す)。増えたディレクトリ自身の
/// 書いた時刻も変わる (guest/chgkinds.golden の sub.create・sub.mkdir・move.down。減ったときは伝わらない: sub.delete)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: `path` へ `name` と `also`、その上のディレクトリへ LAST_WRITE の変化を一つずつ伝える @test(sake::guests chgkinds::the_default_host_matches_windows)
pub fn created(core: &mut Core, env: &mut Env<'_>, path: &FoldedPath, name: Kinds, also: Kinds) -> Result<(), End> {
    changed(core, env, path, name.with(also))?;
    match path.parent() {
        Some(parent) if !core.watches.is_empty() => changed(core, env, &parent, Kinds::LAST_WRITE),
        Some(_) | None => Ok(()),
    }
}

/// 名前 `path` (種類 `kind`) が消えた。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 名前の変化を一つ伝える。ディレクトリなら、それを見張る通知は全て合図され、消えたものになる @test(sake::guests chgkinds::the_default_host_matches_windows)
pub fn removed(core: &mut Core, env: &mut Env<'_>, path: &FoldedPath, kind: Kind) -> Result<(), End> {
    changed(core, env, path, name_kind(kind))?;
    if kind == Kind::Directory {
        let signals = core.watches.vanished(path);
        raise(env, signals)?;
    }
    Ok(())
}

/// 種類 `kind` のものの名前の変化。
///
/// # 契約
/// - 後: ファイルなら FILE_NAME、ディレクトリなら DIR_NAME @kani(change_filter)
#[must_use]
pub const fn name_kind(kind: Kind) -> Kinds {
    match kind {
        Kind::File => Kinds::FILE_NAME,
        Kind::Directory => Kinds::DIR_NAME,
    }
}

/// 名前を移したときに、先で起きたこと。
#[derive(Clone, Copy, Debug)]
pub struct Move {
    /// 置き換えたファイルがあったか。
    pub replaced: bool,
    /// ARCHIVE が新しく付いたか。
    pub archived: bool,
}

/// 名前 `from` (種類 `kind`) を `to` へ移した。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 置き換えたなら先の名前が消えた変化、続けて同じディレクトリの中なら名前の変化を一つ、違うディレクトリなら元から消えた変化と先に増えた変化を伝え、見張るディレクトリの道筋を付け替える (guest/chgkinds.golden の move・move.*・mvdir・own.move) @test(sake::guests chgkinds::the_default_host_matches_windows)
/// - 順序: 変化を伝えてから道筋を付け替える
pub fn renamed(core: &mut Core, env: &mut Env<'_>, (from, to): (&FoldedPath, &FoldedPath), kind: Kind, Move { replaced, archived }: Move) -> Result<(), End> {
    let name = name_kind(kind);
    let also = Kinds::ATTRIBUTES.when(archived);
    if replaced {
        changed(core, env, to, Kinds::FILE_NAME)?;
    }
    if from.parent() == to.parent() {
        changed(core, env, to, name.with(also))?;
    } else {
        changed(core, env, from, name)?;
        created(core, env, to, name, also)?;
    }
    core.watches.renamed(from, to);
    Ok(())
}

/// ファイル `to` へ `len` バイトを写した。`before` は在った先の長さ (無かったなら `None`)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 作ったか空にした変化、長さが 0 でなければ書いた変化、書いた時刻を元に合わせた変化を順に伝える (guest/chgkinds.golden の copy・copy.*) @test(sake::guests chgkinds::the_default_host_matches_windows)
pub fn copied(core: &mut Core, env: &mut Env<'_>, to: &FoldedPath, before: Option<u64>, len: u64) -> Result<(), End> {
    match before {
        None => created(core, env, to, Kinds::FILE_NAME, Kinds::NONE)?,
        Some(before) => changed(core, env, to, emptied(before))?,
    }
    changed(core, env, to, Kinds::SIZE.with(Kinds::LAST_WRITE).when(len > 0))?;
    changed(core, env, to, Kinds::LAST_WRITE)
}

/// 書いたファイルを閉じたか、長さを変えた (`written` が `None` なら変わっていない)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書いた時刻と、変わっていれば大きさと属性の変化を一つ伝える (guest/chgkinds.golden の close.written・rewrite・set_end・fill.again) @test(sake::guests chgkinds::the_default_host_matches_windows)
pub fn written(core: &mut Core, env: &mut Env<'_>, written: Option<Written>) -> Result<(), End> {
    match written {
        Some(written) => changed(core, env, &written.path, Kinds::LAST_WRITE.with(Kinds::SIZE.when(written.sized)).with(Kinds::ATTRIBUTES.when(written.archived))),
        None => Ok(()),
    }
}

/// 伝わる変化を測っていない変更を、見張る通知が一つでもあれば拒む。
///
/// # 契約
/// - 拒む: 開いている通知があれば `case` の `Unsupported`
/// - 後: 通知が一つも無い (伝える相手がいない) @test(sake::guests filelock::the_default_host_matches_windows)
pub fn refuse_watched(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, case: Kernel32Case) -> Result<(), End> {
    if ctx.core().watches.is_empty() { Ok(()) } else { Err(unsupported(api, case)) }
}

