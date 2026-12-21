//! 完全な名前で後から読み込んだゲストの DLL ([`Module`] の `loads` が `Some`): 読み終えたファイルの配置、初期化の関数
//! (DllMain) の呼び出し、読み込んだ数、放すとき。
//!
//! Windows 実機 (guest/loadpath.golden) で測った規則:
//! - DllMain は (基底, DLL_PROCESS_ATTACH, NULL) で呼ばれ、入ったときの最後のエラーは LoadLibraryA を呼ぶ前の値、
//!   LoadLibraryA が戻ったときの最後のエラーは DllMain が残した値。
//! - DllMain が FALSE を返すと、(基底, DLL_PROCESS_DETACH, NULL) で呼んでから外し、NULL と ERROR_DLL_INIT_FAILED。
//! - 読み込んである間の読み込みは数を一つ増やして同じ基底を返し、最後のエラーを変えない。
//! - 数が 0 になる FreeLibrary は DllMain を (基底, DLL_PROCESS_DETACH, NULL) で呼んでから外す。最後のエラーは DllMain が
//!   残した値。他の FreeLibrary は数を減らすだけで、どちらも TRUE。
//! - スレッドの初めと終わり、プロセスの終わりの知らせは、初めから読み込んだ DLL と同じ並びで届く。
//!
//! Windows は DLL の読み込みと知らせを一つの鍵 (ローダーの鍵) で並べる。sake は、初期化の関数を呼んでいる間に他の読み込み・
//! 放し・知らせが重なる実行を `Unsupported` で止める。

#[cfg(kani)]
mod proofs;

use core::num::NonZeroU32;

use kome::{IoId, IoOutcome, ThreadId};

use super::{Module, file_name};
use crate::end::{End, Unsupported};
use crate::guest::Va;
use crate::pe::Import;
use crate::svc::files::FileKey;
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::Kernel32Case;
use crate::win::env::Env;
use crate::win::error::WinError;
use crate::win::{Answered, Core, Reply, Settled, TlsReason, Windows, state};

/// 後から読み込んだ DLL の初期化の関数の段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Phase {
    /// 初期化を終えていて、放し始めていない。
    Ready,
    /// 初期化の関数を呼んでいる (読み込むか放す途中)。
    Entering,
}

/// 初期化の関数が戻った後の続き ([`Then::Library`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LibraryStep {
    /// DLL_PROCESS_ATTACH から戻った。
    Attached,
    /// DLL_PROCESS_ATTACH が FALSE を返した後の、DLL_PROCESS_DETACH から戻った。
    Refused,
    /// 最後の FreeLibrary の DLL_PROCESS_DETACH から戻った。
    Detached,
}

/// ファイルを読んでいる、後から読み込む DLL (要求の番号ごと、[`crate::win::Whole::Library`])。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct LibraryRead {
    /// 読み込みを頼んだ関数。
    pub(in crate::win) api: &'static str,
    /// 覚えるパス (渡した綴り)。
    pub(in crate::win) path: String,
}

/// FreeLibrary の後の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Freed {
    /// 読み込んだまま。残りの数。
    Kept(NonZeroU32),
    /// 数が 0 になった。
    Last,
}

/// 読み込んだ数 `loads` の DLL を一つ放した後。
///
/// # 契約
/// - 後: 数が 1 なら [`Freed::Last`]、他は一つ減らした数 @kani(later_library_counts) @test(sake::guests loadpath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 0 でないことは型が持つ
#[flux_rs::spec(fn(NonZeroU32) -> Freed)]
pub(in crate::win) const fn freed(loads: NonZeroU32) -> Freed {
    match NonZeroU32::new(loads.get().wrapping_sub(1)) {
        Some(rest) => Freed::Kept(rest),
        None => Freed::Last,
    }
}

/// IMAGE_DOS_HEADER の大きさ。
const DOS_HEADER: usize = 64;

/// 中身 `file` が DOS の実行ファイルの頭 (先頭の "MZ" と 64 バイト) を持つか。無いファイルの読み込みは ERROR_BAD_EXE_FORMAT
/// (guest/loadpath.golden の empty・text・mz)。
///
/// # 契約
/// - 後: 64 バイト以上で "MZ" で始まれば真 @kani(later_library_headed) @test(sake::guests loadpath::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(in crate::win) const fn headed(file: &[u8]) -> bool {
    file.len() >= DOS_HEADER && matches!(file.first_chunk::<2>(), Some(b"MZ"))
}

impl Core {
    /// パスが `path` の (大文字と小文字を区別しない) 読み込んだゲストの DLL の基底。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: パスの等しい DLL の基底 @test(sake::guests loadpath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &str) -> Option<u32>)]
    pub(in crate::win) fn library_at(&self, path: &str) -> Option<u32> {
        self.modules.iter().find(|loaded| loaded.path.eq_ignore_ascii_case(path)).map(|loaded| loaded.base)
    }

    /// ファイルの名前が `name` (小文字、拡張子つき) の読み込んだゲストの DLL があるか。
    ///
    /// # 契約
    /// - 後: あれば真 @test(sake::guests loadpath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&Self, &str) -> bool)]
    pub(in crate::win) fn library_named(&self, name: &str) -> bool {
        self.modules.iter().any(|loaded| loaded.name == name)
    }

    /// 読み込んだゲストの DLL `base` をもう一度読み込む。初めから読み込んだ DLL は数えない。
    ///
    /// # 契約
    /// - 前: `base` は読み込んだゲストの DLL @caller
    /// - 拒む: 無い基底は内部の不変条件の違反。初期化の関数を呼んでいる途中か数があふれれば `api` の `Unsupported`
    /// - 後: 後から読み込んだ DLL なら数を一つ増やす @test(sake::guests loadpath::the_default_host_matches_windows)
    /// - 変える: self.modules
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<(), End>)]
    pub(in crate::win) fn count_library(&mut self, api: &'static str, base: u32) -> Result<(), End> {
        let module = self.modules.iter_mut().find(|loaded| loaded.base == base).ok_or(state("読み込んだゲストの DLL が無い"))?;
        let Some(loads) = module.loads else { return Ok(()) };
        if module.phase != Phase::Ready {
            return Err(unsupported(api, Kernel32Case::LoaderBusy));
        }
        module.loads = Some(loads.checked_add(1).ok_or(unsupported(api, Kernel32Case::LoadCountOverflow))?);
        Ok(())
    }

    /// 基底が `base` の読み込んだゲストの DLL。
    ///
    /// # 契約
    /// - 拒む: 無ければ内部の不変条件の違反
    /// - 後: その DLL
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<&mut Module, End>)]
    fn library_mut(&mut self, base: u32) -> Result<&mut Module, End> {
        self.modules.iter_mut().find(|loaded| loaded.base == base).ok_or(state("読み込んだゲストの DLL が無い"))
    }

    /// DLL を置くか放してよいか: どのスレッドも、並びの位置で進む知らせの途中でなく、どの DLL も初期化の関数を呼んでいる途中でない。
    ///
    /// # 契約
    /// - 拒む: 途中のものがあれば `api` の `Unsupported`
    /// - 後: 何も変えない @test(sake::guests loadpath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&Self, &str) -> Result<(), End>)]
    fn loader_idle(&self, api: &'static str) -> Result<(), End> {
        let notifying = self.threads.values().any(|thread| thread.callbacks.iter().any(crate::win::callback::Saved::notifying));
        if notifying || self.modules.iter().any(|loaded| loaded.phase != Phase::Ready) {
            return Err(unsupported(api, Kernel32Case::LoaderBusy));
        }
        Ok(())
    }
}

impl Windows {
    /// 後から読み込む DLL のファイルの読み込みが終端した。ファイルを閉じ、イメージを置いてモジュールの並びの終わりに足す。
    ///
    /// # 契約
    /// - 拒む: 覚えていない要求、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、壊れたイメージ、入口の無い DLL、
    ///   読み込んでいない DLL か後から読み込んだ DLL の import、読む間に別のスレッドが読み込んだ同じ名前の別の DLL、初期化の関数の途中 (どれも測っていない) は
    ///   読み込みを頼んだ関数の `Unsupported`。扱わない形のイメージと TLS のある DLL も `Unsupported`。置けなければ `End`
    /// - 後: DOS の頭の無いファイルは NULL と ERROR_BAD_EXE_FORMAT。読む間に別のスレッドが読み込んでいれば数を増やしてその基底。他は置いた DLL の
    ///   初期化の関数を呼ぶ答え @test(sake::guests loadpath::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 途中まで置いて止まる
    /// - 順序: ファイルを閉じてから置く
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self, &mut Env, IoId, FileKey, IoOutcome, &[u8]) -> Result<Settled, End>)]
    pub(in crate::win) fn library_settled(&mut self, env: &mut Env<'_>, io: IoId, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Settled, End> {
        let LibraryRead { api, path } = self.kernel32.library_reads.remove(&io).ok_or(state("覚えていない DLL の読み込み"))?;
        let expected = self.core.files.length(file).ok_or(state("読んでいる DLL が表に無い"))?;
        let bytes = crate::win::kernel32::file::whole_bytes(outcome, expected, data)?.ok_or(unsupported(api, Kernel32Case::UnopenableLibrary))?;
        self.core.files.end(file, expected, false, env.host);
        self.core.files.close(file, env.host);
        if !headed(bytes) {
            return Ok(Settled::Value(Answered { value: 0, error: WinError::BAD_EXE_FORMAT }));
        }
        if let Some(base) = self.core.library_at(&path) {
            self.core.count_library(api, base)?;
            return Ok(Settled::Kept(base));
        }
        let name = file_name(path.rsplit('\\').next().unwrap_or_default());
        if self.core.library_named(&name) {
            return Err(unsupported(api, Kernel32Case::SameNameLibraryElsewhere));
        }
        let image = match crate::pe::parse_dll(bytes) {
            Ok(image) => image,
            Err(crate::pe::PeError::Unsupported(feature)) => return Err(End::Unsupported(Unsupported::Image(feature))),
            Err(crate::pe::PeError::Truncated(_) | crate::pe::PeError::Malformed(_)) => return Err(unsupported(api, Kernel32Case::UnreadableLibraryImage)),
        };
        if image.tls.is_some() {
            return Err(End::Unsupported(Unsupported::DllTls(name)));
        }
        if image.entry.is_none() {
            return Err(unsupported(api, Kernel32Case::LibraryWithoutEntry));
        }
        self.imports_loaded(api, &image.imports)?;
        self.core.loader_idle(api)?;
        let base = self.add_module(env, image, (name, path), Some(NonZeroU32::MIN))?;
        Ok(Settled::Attach(base))
    }

    /// 後から読み込む DLL の `imports` が、どれも初めから読み込んである DLL (実行ファイルと同じ所の DLL・C のランタイム・互換層の表の DLL) のものか。
    ///
    /// # 契約
    /// - 拒む: 読み込んでいない DLL か後から読み込んだ DLL の import があれば `api` の `Unsupported` (一緒に読み込んで放す規則を測っていない)
    /// - 後: 何も変えない @test(sake::guests loadpath::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&Self, &str, &[Import]) -> Result<(), End>)]
    fn imports_loaded(&self, api: &'static str, imports: &[Import]) -> Result<(), End> {
        for import in imports {
            let name = file_name(&import.module);
            let loaded = match self.core.modules.iter().find(|loaded| loaded.name == name) {
                Some(module) => module.loads.is_none(),
                None => !self.beside_exe(&name) && self.table_loaded(crate::win::kernel32::library::module_stem(&name)),
            };
            if !loaded {
                return Err(unsupported(api, Kernel32Case::LibraryImportsUnloaded));
            }
        }
        Ok(())
    }

    /// 後から読み込んだ DLL `base` の初期化の関数を `reason` で呼ぶ答え。
    ///
    /// # 契約
    /// - 前: `base` は後から読み込んだ DLL @caller
    /// - 拒む: DLL か初期化の関数が無ければ内部の不変条件の違反
    /// - 後: 途中の印を付けて、(基底, `reason`, NULL) で呼び `step` へ続ける答え @test(sake::guests loadpath::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32, TlsReason, LibraryStep) -> Result<Reply, End>)]
    pub(in crate::win) fn enter_library(&mut self, base: u32, reason: TlsReason, step: LibraryStep) -> Result<Reply, End> {
        let module = self.core.library_mut(base)?;
        let target = module.entry.ok_or(state("後から読み込んだ DLL の初期化の関数が無い"))?;
        module.phase = Phase::Entering;
        let args = vec![Arg::Value(base), Arg::Value(reason.value()), Arg::Value(0)];
        Ok(Reply::Call(Callback { target, args, then: Then::Library { base, step } }))
    }

    /// 後から読み込んだ DLL `base` の初期化の関数が `result` を返した。
    ///
    /// # 契約
    /// - 前: [`Windows::enter_library`] の続き @caller
    /// - 拒む: DLL が無ければ内部の不変条件の違反。外せないか最後のエラーを書けなければ `End`
    /// - 後: 初めの知らせが 0 でない値を返せば使えるようにして基底、0 なら終わりの知らせを呼んでから外して NULL と ERROR_DLL_INIT_FAILED。最後の FreeLibrary は外して
    ///   TRUE (最後のエラーは初期化の関数が残した値) @test(sake::guests loadpath::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 並びから外した後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, LibraryStep, u32) -> Result<Reply, End>)]
    pub(in crate::win) fn library_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, base: u32, step: LibraryStep, result: u32) -> Result<Reply, End> {
        match step {
            LibraryStep::Attached if result != FALSE => {
                self.core.library_mut(base)?.phase = Phase::Ready;
                Ok(Reply::Return(base))
            }
            LibraryStep::Attached => self.enter_library(base, TlsReason::ProcessDetach, LibraryStep::Refused),
            LibraryStep::Refused => {
                self.remove_library(env, base)?;
                self.set_last_error(env, thread, WinError::DLL_INIT_FAILED)?;
                Ok(Reply::Return(0))
            }
            LibraryStep::Detached => {
                self.remove_library(env, base)?;
                Ok(Reply::Return(TRUE))
            }
        }
    }

    /// 後から読み込んだ DLL `base` を並びから外し、イメージを外す。
    ///
    /// # 契約
    /// - 拒む: 記録の無いイメージか外せなければ `End`
    /// - 後: DLL は並びに無く、置いたページは空き @test(sake::guests loadpath::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 並びから外した後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32) -> Result<(), End>)]
    fn remove_library(&mut self, env: &mut Env<'_>, base: u32) -> Result<(), End> {
        self.core.modules.retain(|loaded| loaded.base != base);
        self.release_image(env, Va::new(base))
    }

    /// 読み込んだゲストの DLL `base` を一つ放す (FreeLibrary)。
    ///
    /// # 契約
    /// - 前: `base` は読み込んだゲストの DLL @caller
    /// - 拒む: 無い基底は内部の不変条件の違反。最後の一つを、どれかの DLL の初期化の関数か知らせの途中で放せば `FreeLibrary` の `Unsupported`
    /// - 後: 初めから読み込んだ DLL は何もせずに TRUE。後から読み込んだ DLL は [`freed`] の数にして TRUE、数が 0 になれば初期化の関数を DLL_PROCESS_DETACH で
    ///   呼んでから外す答え @test(sake::guests loadpath::the_default_host_matches_windows) @test(sake::guests dynamic::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<Reply, End>)]
    pub(in crate::win) fn free_guest_library(&mut self, base: u32) -> Result<Reply, End> {
        let Some(loads) = self.core.library_mut(base)?.loads else { return Ok(Reply::Return(TRUE)) };
        match freed(loads) {
            Freed::Kept(rest) => {
                self.core.library_mut(base)?.loads = Some(rest);
                Ok(Reply::Return(TRUE))
            }
            Freed::Last => {
                self.core.loader_idle("FreeLibrary")?;
                self.enter_library(base, TlsReason::ProcessDetach, LibraryStep::Detached)
            }
        }
    }
}
