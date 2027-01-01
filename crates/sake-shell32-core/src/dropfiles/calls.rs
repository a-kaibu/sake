//! ファイルを落とす関数 (`DragAcceptFiles`) と、落とされた一覧を読む関数 (`DragQueryFileA`・`W`、`DragQueryPoint`、`DragFinish`)。
//!
//! Windows 実機 (guest/dragaccept.golden): DragAcceptFiles はウィンドウの拡張様式の WS_EX_ACCEPTFILES を立てるか下ろす。ウィンドウでないハンドルは
//! ERROR_INVALID_WINDOW_HANDLE (user32 が断る。guest/dragbad.golden)。様式が
//! 変わらなくても WM_STYLECHANGING と WM_STYLECHANGED (GWL_EXSTYLE、前と後の拡張様式) を送る。最後のエラーは変えない
//! (WM_STYLECHANGED の既定の処理がアイコンを尋ねてプロセスで最初に 0 にしたときだけ 0)。
//!
//! 一覧を読む関数は GlobalLock と GlobalUnlock で挟むので、動かせるブロックの一覧では最後のエラーが 0 になる
//! (guest/dropfiles.golden)。

#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::{ansi, wide};
use sake_winapi::encoding::Encoding;
use sake_winapi::args::{Bool32, Handle, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Found, HEADER, List, Stop, Text, find, lay};
use crate::cases::Shell32Case;
use crate::shell::{Shell, guest, refused};

/// ウィンドウの WS_EX_ACCEPTFILES を合わせ、様式の知らせを送る列の頼み。終われば関数は 0 を返す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcceptFiles {
    /// ウィンドウ。
    pub window: Hwnd,
    /// 立てるか。
    pub accept: bool,
}

/// 頼んだウィンドウが、user32 のウィンドウの表に無いデスクトップなど。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoWindow;

impl Ask for AcceptFiles {
    type Reply = NoWindow;
}

/// `DragAcceptFiles(ウィンドウ, 立てるか)`。
///
/// # 契約
/// - 拒む: ウィンドウの表に無いデスクトップなど (Windows で測っていない)
/// - 後: [`AcceptFiles`] の列を始める @test(only_a_window_accepts_files) @test(sake::guests dragaccept::the_default_host_matches_windows)
#[derive(Debug)]
pub struct DragAcceptFiles;

impl Operation for DragAcceptFiles {
    type Args = (Hwnd, Bool32);
    type State<'a> = ();
    type Ask = AcceptFiles;
    type Next = ();

    fn start((): (), (window, accept): Self::Args) -> Result<Step<AcceptFiles, ()>, Halt> {
        Ok(Step::Ask(AcceptFiles { window, accept: accept.0 != 0 }, ()))
    }

    fn resume((): (), (): (), NoWindow: NoWindow) -> Result<Step<AcceptFiles, ()>, Halt> {
        Err(refused(Shell32Case::DragNoWindow))
    }
}

/// 読んだ一覧と、その読み方が変える最後のエラー。
struct Opened {
    list: List,
    /// GlobalUnlock が最後のエラーを 0 にするか。
    resets_error: bool,
}

impl Opened {
    /// 値 `value` の答え。`error` は関数の置く最後のエラーで、GlobalUnlock の置く 0 が後から勝つ。
    const fn answer(&self, value: u32, error: Option<WinError>) -> Answer {
        match error {
            _ if self.resets_error => Answer::fail(WinError::SUCCESS, value),
            Some(error) => Answer::fail(error, value),
            None => Answer::new(value),
        }
    }
}

/// 一覧のブロック `drop` の頭を読む。NULL は番地 0 の一覧。
fn opened(state: &mut dyn Shell, drop: Handle) -> Result<Opened, Halt> {
    let (at, resets_error) = if drop.0 == 0 {
        (0, false)
    } else {
        let block = state.block(drop)?;
        (block.at, block.resets_error)
    };
    let header = guest(state).read::<HEADER>(Va::new(at))?;
    Ok(Opened { list: List::new(at, header), resets_error })
}

/// 一覧の名前を、呼び手の文字にする。形が変わったかも返す。
fn converted(state: &dyn Shell, name: Text, chars: Encoding) -> Option<(Text, bool)> {
    let page = state.code_page();
    Some(match (name, chars) {
        (name @ Text::Ansi(_), Encoding::Ansi) | (name @ Text::Wide(_), Encoding::Wide) => (name, false),
        (Text::Ansi(bytes), Encoding::Wide) => (Text::Wide(wide(&bytes, page)?), true),
        (Text::Wide(units), Encoding::Ansi) => (Text::Ansi(ansi(&units, page)?), true),
    })
}

/// `DragQueryFile` の引数: 一覧、番号、入れ物、その大きさ。
type QueryFile = (Handle, Number, Va, Number);

/// `DragQueryFile` の A か W。
///
/// # 契約
/// - 拒む: グローバルのブロックでないハンドル、終わらない一覧、コードページに無い名前
/// - 後: NULL の一覧は 0。番号が 0xFFFFFFFF なら名前の数、他の無い番号は 0。あれば入れ物へ入る分を書いて文字の数 (入れ物が NULL か大きさ 0 なら長さだけ)。
///   別の文字にして切ったら、固定のブロックでは最後のエラーが ERROR_INSUFFICIENT_BUFFER @test(both_forms_read_the_dropped_names) @test(sake::guests dropfiles::the_default_host_matches_windows)
fn query_file(state: &mut dyn Shell, chars: Encoding, (drop, index, buffer, room): QueryFile) -> Result<Answer, Halt> {
    if drop.0 == 0 {
        return Ok(Answer::new(0));
    }
    let opened = opened(state, drop)?;
    let unreadable = || refused(Shell32Case::UnreadableDropList);
    let name = match find(opened.list, index.0, |at, width| guest(state).read_vec(Va::new(at), width)) {
        Ok(Found::Without(value)) => return Ok(opened.answer(value, None)),
        Ok(Found::Name(name)) => name,
        Err(Stop::Read(halt)) => return Err(halt),
        Err(Stop::Endless) => return Err(unreadable()),
    };
    let (name, changed) = converted(state, name, chars).ok_or_else(unreadable)?;
    let laid = lay(&name, room.0, buffer.get() != 0).ok_or_else(|| refused(Shell32Case::UnwritableBuffer))?;
    if !laid.bytes.is_empty() {
        guest(state).write(buffer, &laid.bytes)?;
    }
    Ok(opened.answer(laid.value, (laid.cut && changed).then_some(WinError::INSUFFICIENT_BUFFER)))
}

/// `DragQueryFileA(一覧, 番号, 入れ物, 大きさ)`。
///
/// # Errors
/// [`query_file`] の拒むものと、触れられない番地。
pub fn drag_query_file_a(state: &mut dyn Shell, args: QueryFile) -> Result<Answer, Halt> {
    query_file(state, Encoding::Ansi, args)
}

/// `DragQueryFileW(一覧, 番号, 入れ物, 大きさ)`。
///
/// # Errors
/// [`query_file`] の拒むものと、触れられない番地。
pub fn drag_query_file_w(state: &mut dyn Shell, args: QueryFile) -> Result<Answer, Halt> {
    query_file(state, Encoding::Wide, args)
}

/// `DragQueryPoint(一覧, 出力先)`。
///
/// # 契約
/// - 拒む: グローバルのブロックでないハンドル
/// - 後: 落とした位置を書き、クライアント領域に落としたなら TRUE @test(the_point_is_copied_and_the_block_is_freed_once) @test(sake::guests dropfiles::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、触れられない番地。
pub fn drag_query_point(state: &mut dyn Shell, (drop, point): (Handle, Va)) -> Result<Answer, Halt> {
    let opened = opened(state, drop)?;
    guest(state).write(point, &opened.list.point)?;
    Ok(opened.answer(u32::from(!opened.list.nonclient), None))
}

/// `DragFinish(一覧)`。
///
/// # 契約
/// - 拒む: NULL でもグローバルのブロックでもないハンドル
/// - 後: NULL は何もしない。他はブロックを GlobalFree と同じに返し、最後のエラーは変えない @test(the_point_is_copied_and_the_block_is_freed_once) @test(sake::guests dropfiles::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn drag_finish(state: &mut dyn Shell, (drop,): (Handle,)) -> Result<Answer, Halt> {
    if drop.0 != 0 {
        state.free_block(drop)?;
    }
    Ok(Answer::new(0))
}
