//! 道筋からファイルの見せる名前を取る `GetFileTitle` (A と W)。
//!
//! 測った決まり (guest/filetitle.h):
//! - 名前は最後の `\` の後ろで、`/` は他の字と同じ。終わりの `\` 一つは落とす。
//! - `\` で終わらない相対の道筋では、終わりの `.` を落とす (`*` のすぐ後の `.` は残す)。根のドライブからの道筋では残す。
//! - ショートカットなどの見せない拡張子は、名前の初めでなければ見せない。他の拡張子は見せる (808 の設定)。
//! - 名前と終わりの 0 が大きさに収まれば書いて 0、収まらなければ要る大きさを返して何も書かない。NULL か空の道筋は -10。
//! - 答えのある道筋は最後のエラーを 0 にし、NULL の道筋は変えない。空の道筋は、プロセスで初めの (NULL でない道筋の) 呼び出しだけが 0 にする。

use core::marker::PhantomData;

use sake_kernel32_core::codepage::cp932::Invalid;
use sake_kernel32_core::codepage::{CodePage, ansi, widen};
use sake_save::Save;
use sake_winapi::args::DataLength;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use crate::cases::Comdlg32Case;
use crate::title::{Refusal, shown_name};

/// NULL か空の道筋の答え (負の値を 32 ビットにした -10)。
const NO_PATH: u32 = 10u32.wrapping_neg();

/// 道筋を見る関数を呼んだことがあるか (初めの呼び出しだけが、空の道筋でも最後のエラーを 0 にする)。
#[derive(Debug, Default, Save)]
pub struct Begun {
    /// 呼んだことがあるか。
    begun: bool,
}

impl Begun {
    /// 道筋を見る関数を呼んだことにする。プロセスで初めてなら真。
    const fn begin(&mut self) -> bool {
        !core::mem::replace(&mut self.begun, true)
    }
}

/// GetFileTitle の借りるもの。
pub struct Titles<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// プロセスの ANSI コードページ。
    pub code_page: CodePage,
    /// 呼んだことがあるか。
    pub begun: &'a mut Begun,
}

/// 名前を見せる仕事を始めたことを記録する頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown;

impl Ask for Shown {
    type Reply = ();
}

/// 道筋を読んだ後の続き。
#[derive(Clone, Debug, Save)]
pub struct Reading {
    /// 道筋の UTF-16 の単位。
    path: Vec<u16>,
    /// 名前の出力先。
    title: Va,
    /// 出力先の大きさ (字の数)。
    size: u16,
}

/// 文字の幅ごとの読み書き。
pub trait Width {
    /// `at` の道筋を UTF-16 の単位で読む。
    ///
    /// # Errors
    ///
    /// 読めない道筋は扱わない。
    fn path(guest: &mut Guest<'_>, at: Va, code_page: CodePage) -> Result<Vec<u16>, Halt>;

    /// 名前 `name` を見せる形にする。`whole` は名前が道筋の終わりまで続くか。長さと、終わりの 0 を除くバイト。
    ///
    /// # Errors
    ///
    /// 扱わない名前。
    fn title(name: &[u16], whole: bool, size: u16, code_page: CodePage) -> Result<(usize, Vec<u8>), Halt>;

    /// 終わりの 0。
    const TERMINATOR: &'static [u8];
    /// NULL の出力先でも要る大きさを返すか。
    const NULL_ASKS: bool;
}

/// 読めない道筋。
fn unreadable() -> Halt {
    Halt::Refused(Comdlg32Case::UnreadablePath.into())
}

/// ANSI の関数。
pub struct Narrow;

impl Width for Narrow {
    const TERMINATOR: &'static [u8] = &[0];
    const NULL_ASKS: bool = false;

    fn path(guest: &mut Guest<'_>, at: Va, code_page: CodePage) -> Result<Vec<u16>, Halt> {
        let mut bytes = refuse_fault(guest.c_string(at, usize::MAX), Comdlg32Case::UnreadablePath)?.ok_or_else(unreadable)?;
        // 終わりの 0 も一緒に広げる (2 バイトの字の先頭のバイトが 0 の前にあるとき、広げ方が変わる)。
        bytes.push(0);
        let mut units = widen(&bytes, code_page, Invalid::Replace).ok_or_else(unreadable)?;
        units.pop();
        Ok(units)
    }

    fn title(name: &[u16], whole: bool, size: u16, code_page: CodePage) -> Result<(usize, Vec<u8>), Halt> {
        let bytes = ansi(name, code_page).ok_or_else(unreadable)?;
        if (bytes.len() != name.len() || !whole) && usize::from(size) <= bytes.len() {
            return Err(Halt::Refused(Comdlg32Case::ShortAnsiTitle.into()));
        }
        Ok((bytes.len(), bytes))
    }
}

/// UTF-16 の関数。
pub struct Wide;

impl Width for Wide {
    const TERMINATOR: &'static [u8] = &[0, 0];
    const NULL_ASKS: bool = true;

    fn path(guest: &mut Guest<'_>, at: Va, _: CodePage) -> Result<Vec<u16>, Halt> {
        refuse_fault(guest.wide_string(at, usize::MAX), Comdlg32Case::UnreadablePath)?.ok_or_else(unreadable)
    }

    fn title(name: &[u16], _: bool, _: u16, _: CodePage) -> Result<(usize, Vec<u8>), Halt> {
        Ok((name.len(), name.iter().flat_map(|unit| unit.to_le_bytes()).collect()))
    }
}

/// `GetFileTitle(lpszFile, lpszTitle, cchSize)`。
pub struct FileTitle<W>(PhantomData<W>);

impl<W: Width> Operation for FileTitle<W> {
    type Args = (Va, Va, DataLength);
    type State<'a> = Titles<'a>;
    type Ask = Shown;
    type Next = Reading;

    fn start(mut view: Titles<'_>, (file, title, size): (Va, Va, DataLength)) -> Result<Step<Shown, Reading>, Halt> {
        if file.get() == 0 {
            return Ok(Step::Done(Answer::new(NO_PATH)));
        }
        let path = W::path(&mut view.guest, file, view.code_page)?;
        let first = view.begun.begin();
        if path.is_empty() {
            return Ok(Step::Done(if first { Answer::fail(WinError::SUCCESS, NO_PATH) } else { Answer::new(NO_PATH) }));
        }
        // 大きさの引数は WORD。
        let [low, high, _, _] = size.0.to_le_bytes();
        Ok(Step::Ask(Shown, Reading { path, title, size: u16::from_le_bytes([low, high]) }))
    }

    fn resume(mut view: Titles<'_>, Reading { path, title, size }: Reading, (): ()) -> Result<Step<Shown, Reading>, Halt> {
        let shown = shown_name(&path).map_err(|refusal| {
            Halt::Refused(match refusal {
                Refusal::LongPath => Comdlg32Case::LongPath.into(),
                Refusal::OtherPathForm => Comdlg32Case::OtherPathForm.into(),
            })
        })?;
        let (len, mut bytes) = W::title(&shown.name, shown.whole, size, view.code_page)?;
        if usize::from(size) <= len || (title.get() == 0 && W::NULL_ASKS) {
            let needed = u32::try_from(len.saturating_add(1)).map_err(|_| Halt::Refused(Comdlg32Case::LongPath.into()))?;
            return Ok(Step::Done(Answer::fail(WinError::SUCCESS, needed)));
        }
        if title.get() != 0 {
            bytes.extend_from_slice(W::TERMINATOR);
            refuse_fault(view.guest.write(title, &bytes), Comdlg32Case::UnwritableTitle)?;
        }
        Ok(Step::Done(Answer::fail(WinError::SUCCESS, 0)))
    }
}
