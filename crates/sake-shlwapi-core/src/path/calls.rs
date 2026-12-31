//! shlwapi のパスの関数 (PathRemoveFileSpec など 24 種の A と W)。
//!
//! 規則は親の module (純な関数) にあり、Windows 実機の格子 (guest/pathgrid.h: 英語版の CI と日本語版の 808 で測った
//! guest/pathgrid.golden・pathgridw.golden・pathgrid.ja-golden) と全ての行で照らす。ここはゲストの文字列を読み、規則の
//! 答えのうち変わった単位だけを書き戻し、返り値を作る。
//!
//! 測った最後のエラー: W の関数は変えない。A の関数は、プロセスで初めて空でない文字列に呼んだときに一度だけ
//! ERROR_SXS_KEY_NOT_FOUND (0x36B7) にすることがあり、日本語版 (808) では PathRemoveFileSpecA の初めの呼び出しがそうする
//! (英語版の CI では PathFindFileNameA で変わる。どちらも guest/pathgrid.h の warm の行)。その後と空の文字列では変えない。
//!
//! 測っていない使い方 (NULL の文字列・NULL の拡張子の PathRenameExtension、読めない・書けない文字列、MAX_PATH を超える
//! 文字列、初めの A の呼び出しが PathRemoveFileSpecA でないとき、W の後の初めの A の呼び出し) は `Refused`。

use sake_winapi::encoding::Encoding;
use core::marker::PhantomData;

use sake_kernel32_core::codepage::{CodePage, cp932};
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer as Reply, Halt, Operation, Step, refuse_fault};

use super::{Answer, Buffer, DOT_EXE, Form, MAX_PATH, Op, Walk, apply, walks};
use crate::cases::ShlwapiCase;
use crate::find::calls::{Prepare, Prepared};
use crate::view::Texts;

pub mod join;
pub mod look;
#[cfg(test)]
mod tests;

/// コードページ `code_page` の A の関数の形。
///
/// # 契約
/// - 後: 932 は先頭のバイトと次のバイトで一つの字、他はどのバイトも一つの字 @test(sake-shlwapi-core::path::calls tests::the_rules_match_the_windows_grids)
#[must_use]
pub const fn form(code_page: CodePage) -> Form {
    match code_page {
        CodePage::Japanese => Form::Ansi(Walk::Paired(cp932::is_lead)),
        CodePage::Western => Form::Ansi(Walk::Single),
    }
}

/// 族 `family` の文字列の形。
pub(crate) const fn form_of(code_page: CodePage, family: Encoding) -> Form {
    match family {
        Encoding::Ansi => form(code_page),
        Encoding::Wide => Form::Wide,
    }
}

/// ゲストの文字列 `at` (終わりの 0 まで) を単位の列で読む (終わりの 0 を含めない。A はバイトを単位にする)。
pub(crate) fn read_units(state: &mut Texts<'_>, family: Encoding, at: Va) -> Result<Vec<u16>, Halt> {
    let unreadable = Halt::Refused(ShlwapiCase::UnreadablePath.into());
    let read = match family {
        Encoding::Ansi => refuse_fault(state.guest.c_string(at, usize::MAX), ShlwapiCase::UnreadablePath)?.map(|bytes| bytes.into_iter().map(u16::from).collect()),
        Encoding::Wide => refuse_fault(state.guest.wide_string(at, usize::MAX), ShlwapiCase::UnreadablePath)?,
    };
    read.ok_or(unreadable)
}

/// [`read_units`] のうち、MAX_PATH までの文字列。
fn read_text(state: &mut Texts<'_>, family: Encoding, at: Va) -> Result<Vec<u16>, Halt> {
    let units = read_units(state, family, at)?;
    if units.len() > MAX_PATH {
        return Err(Halt::Refused(ShlwapiCase::LongPath.into()));
    }
    Ok(units)
}

/// 単位の列のゲストのバイト。
pub(crate) fn bytes_of(family: Encoding, units: &[u16]) -> Vec<u8> {
    match family {
        // A の単位はゲストのバイトか規則が足す ASCII の字なので、下のバイトがそのバイト。
        Encoding::Ansi => units.iter().map(|&unit| unit.to_le_bytes()[0]).collect(),
        Encoding::Wide => units.iter().flat_map(|&unit| unit.to_le_bytes()).collect(),
    }
}

/// 初めての字の歩きの後で書くものと、返すもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Pending {
    /// 書き始める番地。
    pub to: u32,
    /// 書くバイト (無ければ空)。
    pub bytes: Vec<u8>,
    /// 返り値。
    pub value: u32,
    /// 字の歩きより勝つ最後のエラー。
    pub error: Option<WinError>,
}

/// `pending` を書いて返す。`walked` は字の歩きの準備が残す最後のエラー。
pub(crate) fn finish(state: &mut Texts<'_>, Pending { to, bytes, value, error }: Pending, walked: Option<WinError>) -> Result<Reply, Halt> {
    if !bytes.is_empty() {
        refuse_fault(state.guest.write(Va::new(to), &bytes), ShlwapiCase::UnwritablePath)?;
    }
    Ok(match error.or(walked) {
        Some(error) => Reply::fail(error, value),
        None => Reply::new(value),
    })
}

/// A の関数が字を歩くなら、準備を頼んでから `pending` を済ませる。他は直ぐに済ませる。
pub(crate) fn walking(mut state: Texts<'_>, api: &'static str, family: Encoding, walked: bool, pending: Pending) -> Result<Step<Prepare, Pending>, Halt> {
    if family == Encoding::Ansi && walked {
        return Ok(Step::Ask(Prepare { api, walks: true, sorts: false }, pending));
    }
    Ok(Step::Done(finish(&mut state, pending, None)?))
}

/// A の関数が初めて字を歩く準備を待つ関数の、呼ばれたときの働き。
pub trait Walked {
    /// 引数の組。
    type Args: PortableArgs;
    /// 呼ばれたとき。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(state: Texts<'_>, args: Self::Args) -> Result<Step<Prepare, Pending>, Halt>;
}

/// 準備を待つ関数の処理。準備が済んだら、残した書き込みと答えを済ませる。
pub struct Walking<T>(PhantomData<T>);

impl<T: Walked> Operation for Walking<T> {
    type Args = T::Args;
    type State<'a> = Texts<'a>;
    type Ask = Prepare;
    type Next = Pending;

    fn start(state: Texts<'_>, args: T::Args) -> Result<Step<Prepare, Pending>, Halt> {
        T::begin(state, args)
    }

    fn resume(mut state: Texts<'_>, pending: Pending, reply: Prepared) -> Result<Step<Prepare, Pending>, Halt> {
        Ok(Step::Done(finish(&mut state, pending, reply.converted)?))
    }
}

/// パスの関数の一つ。
pub trait PathCall {
    /// 関数の名前。
    const API: &'static str;
    /// 引数の文字列の族。
    const FAMILY: Encoding;
    /// 規則。
    const OP: Op;
    /// 引数の組。
    type Args: PortableArgs;
    /// 道筋と、拡張子の引数。
    fn paths(args: Self::Args) -> (Va, Option<Va>);
}

macro_rules! path_call {
    ($name:ident, $api:literal, $family:ident, $op:ident) => {
        #[doc = concat!("`", $api, "(道筋)`。")]
        pub struct $name;

        impl PathCall for $name {
            const API: &'static str = $api;
            const FAMILY: Encoding = Encoding::$family;
            const OP: Op = Op::$op;
            type Args = (Va,);

            fn paths((path,): (Va,)) -> (Va, Option<Va>) {
                (path, None)
            }
        }
    };
    ($name:ident, $api:literal, $family:ident, $op:ident, ext) => {
        #[doc = concat!("`", $api, "(道筋, 拡張子)`。")]
        pub struct $name;

        impl PathCall for $name {
            const API: &'static str = $api;
            const FAMILY: Encoding = Encoding::$family;
            const OP: Op = Op::$op;
            type Args = (Va, Va);

            fn paths((path, ext): (Va, Va)) -> (Va, Option<Va>) {
                (path, Some(ext))
            }
        }
    };
}

path_call!(PathRemoveFileSpecA, "PathRemoveFileSpecA", Ansi, RemoveFileSpec);
path_call!(PathRemoveFileSpecW, "PathRemoveFileSpecW", Wide, RemoveFileSpec);
path_call!(PathRemoveBackslashA, "PathRemoveBackslashA", Ansi, RemoveBackslash);
path_call!(PathRemoveBackslashW, "PathRemoveBackslashW", Wide, RemoveBackslash);
path_call!(PathAddBackslashA, "PathAddBackslashA", Ansi, AddBackslash);
path_call!(PathAddBackslashW, "PathAddBackslashW", Wide, AddBackslash);
path_call!(PathStripPathA, "PathStripPathA", Ansi, StripPath);
path_call!(PathStripPathW, "PathStripPathW", Wide, StripPath);
path_call!(PathStripToRootA, "PathStripToRootA", Ansi, StripToRoot);
path_call!(PathStripToRootW, "PathStripToRootW", Wide, StripToRoot);
path_call!(PathRemoveExtensionA, "PathRemoveExtensionA", Ansi, RemoveExtension);
path_call!(PathRemoveExtensionW, "PathRemoveExtensionW", Wide, RemoveExtension);
path_call!(PathUnquoteSpacesA, "PathUnquoteSpacesA", Ansi, UnquoteSpaces);
path_call!(PathUnquoteSpacesW, "PathUnquoteSpacesW", Wide, UnquoteSpaces);
path_call!(PathRemoveBlanksA, "PathRemoveBlanksA", Ansi, RemoveBlanks);
path_call!(PathRemoveBlanksW, "PathRemoveBlanksW", Wide, RemoveBlanks);
path_call!(PathRemoveArgsA, "PathRemoveArgsA", Ansi, RemoveArgs);
path_call!(PathRemoveArgsW, "PathRemoveArgsW", Wide, RemoveArgs);
path_call!(PathQuoteSpacesA, "PathQuoteSpacesA", Ansi, QuoteSpaces);
path_call!(PathQuoteSpacesW, "PathQuoteSpacesW", Wide, QuoteSpaces);
path_call!(PathAddExtensionA, "PathAddExtensionA", Ansi, AddExtension, ext);
path_call!(PathAddExtensionW, "PathAddExtensionW", Wide, AddExtension, ext);
path_call!(PathRenameExtensionA, "PathRenameExtensionA", Ansi, RenameExtension, ext);
path_call!(PathRenameExtensionW, "PathRenameExtensionW", Wide, RenameExtension, ext);
path_call!(PathIsRelativeA, "PathIsRelativeA", Ansi, IsRelative);
path_call!(PathIsRelativeW, "PathIsRelativeW", Wide, IsRelative);
path_call!(PathIsUNCA, "PathIsUNCA", Ansi, IsUnc);
path_call!(PathIsUNCW, "PathIsUNCW", Wide, IsUnc);
path_call!(PathIsNetworkPathA, "PathIsNetworkPathA", Ansi, IsNetworkPath);
path_call!(PathIsNetworkPathW, "PathIsNetworkPathW", Wide, IsNetworkPath);
path_call!(PathIsRootA, "PathIsRootA", Ansi, IsRoot);
path_call!(PathIsRootW, "PathIsRootW", Wide, IsRoot);
path_call!(PathGetDriveNumberA, "PathGetDriveNumberA", Ansi, GetDriveNumber);
path_call!(PathGetDriveNumberW, "PathGetDriveNumberW", Wide, GetDriveNumber);
path_call!(PathIsFileSpecA, "PathIsFileSpecA", Ansi, IsFileSpec);
path_call!(PathIsFileSpecW, "PathIsFileSpecW", Wide, IsFileSpec);
path_call!(PathIsUNCServerA, "PathIsUNCServerA", Ansi, IsUncServer);
path_call!(PathIsUNCServerW, "PathIsUNCServerW", Wide, IsUncServer);
path_call!(PathIsUNCServerShareA, "PathIsUNCServerShareA", Ansi, IsUncServerShare);
path_call!(PathIsUNCServerShareW, "PathIsUNCServerShareW", Wide, IsUncServerShare);
path_call!(PathFindFileNameA, "PathFindFileNameA", Ansi, FindFileName);
path_call!(PathFindFileNameW, "PathFindFileNameW", Wide, FindFileName);
path_call!(PathFindExtensionA, "PathFindExtensionA", Ansi, FindExtension);
path_call!(PathFindExtensionW, "PathFindExtensionW", Wide, FindExtension);
path_call!(PathSkipRootA, "PathSkipRootA", Ansi, SkipRoot);
path_call!(PathSkipRootW, "PathSkipRootW", Wide, SkipRoot);
path_call!(PathFindNextComponentA, "PathFindNextComponentA", Ansi, FindNextComponent);
path_call!(PathFindNextComponentW, "PathFindNextComponentW", Wide, FindNextComponent);
path_call!(PathGetArgsA, "PathGetArgsA", Ansi, GetArgs);
path_call!(PathGetArgsW, "PathGetArgsW", Wide, GetArgs);

/// パスの関数の本体: 文字列を読み、規則を施し、変わった単位を書き戻して返り値を作る。
///
/// # 契約
/// - 拒む: NULL の文字列、NULL の拡張子の PathRenameExtension、読めない・書けない文字列と拡張子、MAX_PATH を超える文字列は `Refused` (NULL の PathIsNetworkPath は偽)
/// - 後: [`apply`] の答え (位置は道筋からの単位の数の番地、NULL は 0、真偽は 1 と 0、返り値の無い関数は 0) を返し、書き換えたバッファの変わった単位を書く。初めて字を歩く A の呼び出しは準備の最後のエラー @test(sake-shlwapi-core::path::calls tests::a_path_is_rewritten_like_the_rules) @test(sake::guests pathgrid::the_default_host_matches_windows) @test(sake::guests pathgridw::the_default_host_matches_windows) @test(sake::guests japan::pathgrid::the_japanese_host_matches_windows)
pub struct PathOp<C>(PhantomData<C>);

impl<C: PathCall> Walked for PathOp<C> {
    type Args = C::Args;

    fn begin(mut state: Texts<'_>, args: C::Args) -> Result<Step<Prepare, Pending>, Halt> {
        let (path, ext) = C::paths(args);
        let null = Halt::Refused(ShlwapiCase::UnmeasuredNullPath.into());
        if path.get() == 0 {
            return if C::OP == Op::IsNetworkPath { Ok(Step::Done(Reply::new(0))) } else { Err(null) };
        }
        let family = C::FAMILY;
        let text = read_text(&mut state, family, path)?;
        let ext = match ext {
            None => Vec::new(),
            Some(at) if at.get() == 0 && C::OP == Op::AddExtension => DOT_EXE.to_vec(),
            Some(at) if at.get() == 0 => return Err(null),
            Some(at) => read_text(&mut state, family, at)?,
        };
        let form = form_of(state.code_page, family);
        let walked = walks(form, C::OP, &text);
        let mut buffer = Buffer::new(&text);
        let answer = apply(form, C::OP, &text, &ext, &mut buffer);
        let mut was = text;
        was.push(0);
        let now = buffer.units();
        let differs = |i: usize| was.get(i) != now.get(i);
        let long = Halt::Refused(ShlwapiCase::LongPath.into());
        let (to, bytes) = match ((0..now.len()).find(|&i| differs(i)), (0..now.len()).rfind(|&i| differs(i))) {
            (Some(first), Some(last)) => {
                let changed = now.get(first..last.saturating_add(1)).ok_or(long)?;
                (family.place(path.get(), first).ok_or(long)?, bytes_of(family, changed))
            }
            (Some(_) | None, _) => (0, Vec::new()),
        };
        let value = match answer {
            Answer::Flag(flag) => u32::from(flag),
            Answer::Place(None) | Answer::Nothing => 0,
            Answer::Place(Some(place)) => family.place(path.get(), place).ok_or(long)?,
            Answer::Number(number) => number.cast_unsigned(),
        };
        walking(state, C::API, family, walked, Pending { to, bytes, value, error: None })
    }
}
