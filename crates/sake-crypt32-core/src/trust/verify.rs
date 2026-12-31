//! WinVerifyTrust。値は Windows 実機 (guest/wintrust.golden)。

use sake_kernel32_core::files::chars::Chars;
use sake_ordered::BTreeSet;
use sake_save::Save;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};
use sake_winapi::word::Word;
use sake_winfiles::directories::Directories;
use sake_winfiles::path::reading::read_path;
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::{Data, data, data_size, file_info, file_size, state_at};
use crate::authenticode::{Judged, Status, judge};

#[cfg(test)]
mod tests;

sake_core::cases! {
    /// wintrust の、扱わない使い方。
    WintrustCase {
        UnreadAction = "WINTRUST_ACTION_GENERIC_VERIFY_V2 でない WinVerifyTrust",
        UnreadData = "画面なし・失効を調べないファイルの検証でない WINTRUST_DATA",
        UnreadablePointer = "読めない番地",
        UnwritableOut = "書けない出力",
        UnopenableFile = "読めないファイルの WinVerifyTrust",
        UnreadSignature = "戻り値を測っていない形の署名",
        UnknownState = "渡していない状態のハンドル",
        HeapExhausted = "状態のハンドルのヒープが取れない",
    }
}

/// WINTRUST_ACTION_GENERIC_VERIFY_V2。
const GENERIC_VERIFY_V2: [u32; 4] = [0x00aa_c56b, 0x11d0_cd44, 0xc000_c28c, 0xee95_c24f];
/// WTD_UI_NONE。
const NO_UI: u32 = 2;
/// WTD_CHOICE_FILE。
const FILE_CHOICE: u32 = 1;
/// WTD_STATEACTION_VERIFY。
const VERIFY: u32 = 1;
/// WTD_STATEACTION_CLOSE。
const CLOSE: u32 = 2;
/// WTD_CACHE_ONLY_URL_RETRIEVAL。
const CACHE_ONLY: u32 = 0x1000;
/// 状態のハンドルのブロックの大きさ。
const STATE_SIZE: u32 = 8;

/// 判定の後に読み込まれている DLL の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loaded {
    /// 鎖をたどらなかった判定。
    Unsigned,
    /// 鎖をたどって信頼できなかった判定。
    Signed,
    /// 信頼できた判定。
    Accepted,
}

/// 関数の借りる口。
pub trait Verifier {
    /// 呼んだプロセスのメモリとヒープ。
    fn blocks(&mut self) -> &mut dyn Blocks;
    /// 名前を読む今のディレクトリ。
    fn names(&mut self) -> Box<dyn Directories + '_>;
    /// 渡して閉じていない状態のハンドル。
    fn states(&mut self) -> &mut BTreeSet<u32>;
    /// プログラムの番地の幅。
    fn word(&self) -> Word;
    /// 今の時刻 (FILETIME)。
    fn now(&mut self) -> u64;
    /// 判定が DLL の組 `loaded` を読み込んだ。
    fn loaded(&mut self, loaded: Loaded);
}

/// ファイルを読むのを待つ WinVerifyTrust。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Waiting {
    /// 状態のハンドルを書く欄。作らなければ `None`。
    handle: Option<HandleOut>,
}

fn refused(case: WintrustCase) -> Halt {
    Halt::Refused(case.into())
}

fn guest(blocks: &mut dyn Blocks) -> Guest<'_> {
    let process = blocks.process();
    Guest::new(blocks, process)
}

/// `at` の `len` バイトを読む。
fn bytes(state: &mut dyn Verifier, at: Va, len: u32) -> Result<Vec<u8>, Halt> {
    let mut read = vec![0; sake_num::host_len(len)];
    refuse_fault(guest(state.blocks()).read_into(at, &mut read), WintrustCase::UnreadablePointer)?;
    Ok(read)
}

/// 構造体の欄の番地。4 GiB から先は読めない。
fn address(pointer: u64) -> Result<Va, Halt> {
    u32::try_from(pointer).map(Va::new).map_err(|_| refused(WintrustCase::UnreadablePointer))
}

/// hWVTStateData の欄 `out` にハンドル `value` を書く。
fn put(state: &mut dyn Verifier, out: HandleOut, value: u32) -> Result<(), Halt> {
    refuse_fault(guest(state.blocks()).write(out.at(), &out.encoded(value)), WintrustCase::UnwritableOut)
}

/// 判定に対応する戻り値 (失敗の戻り値は最後のエラーにも書く値と同じ)。
const fn error_of(status: Status) -> WinError {
    match status {
        Status::Trusted => WinError::SUCCESS,
        Status::NoSignature => WinError::TRUST_NOSIGNATURE,
        Status::UnknownForm => WinError::TRUST_SUBJECT_FORM_UNKNOWN,
        Status::BadDigest => WinError::TRUST_BAD_DIGEST,
        Status::BadCertificate => WinError::TRUST_CERT_SIGNATURE,
        Status::UntrustedRoot => WinError::CERT_UNTRUSTEDROOT,
    }
}

/// 判定 `judged` の読み込む DLL の組。
const fn loaded_by(judged: Judged) -> Loaded {
    match (judged.status, judged.chained) {
        (Status::Trusted, _) => Loaded::Accepted,
        (Status::NoSignature | Status::UnknownForm | Status::BadDigest | Status::BadCertificate | Status::UntrustedRoot, true) => Loaded::Signed,
        (Status::NoSignature | Status::UnknownForm | Status::BadDigest | Status::BadCertificate | Status::UntrustedRoot, false) => Loaded::Unsigned,
    }
}

/// 状態のハンドルを閉じる。
fn close(state: &mut dyn Verifier, request: Data, out: HandleOut) -> Result<Answer, Halt> {
    if request.state != 0 {
        let handle = u32::try_from(request.state).map_err(|_| refused(WintrustCase::UnknownState))?;
        if !state.states().remove(&handle) || !state.blocks().give(handle)? {
            return Err(refused(WintrustCase::UnknownState));
        }
        put(state, out, 0)?;
    }
    Ok(Answer::new(0))
}

/// 読んだ中身か、読めない訳 `read` の答え。状態を作る呼び出しならハンドルを渡す。
fn conclude(state: &mut dyn Verifier, read: Result<Vec<u8>, Unread>, waiting: Waiting) -> Result<Answer, Halt> {
    let error = match read {
        Ok(file) => {
            let now = state.now();
            let judged = judge(&file, now).ok_or(refused(WintrustCase::UnreadSignature))?;
            state.loaded(loaded_by(judged));
            error_of(judged.status)
        }
        Err(Unread::Missing) => WinError::CRYPT_FILE_ERROR,
        Err(Unread::Empty) => WinError::TRUST_SUBJECT_FORM_UNKNOWN,
        Err(Unread::NoDirectory | Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::NoResources | Unread::Changed) => {
            return Err(refused(WintrustCase::UnopenableFile));
        }
    };
    if let Some(out) = waiting.handle {
        let handle = state.blocks().take(STATE_SIZE, false)?.ok_or(refused(WintrustCase::HeapExhausted))?;
        state.states().insert(handle);
        put(state, out, handle)?;
    }
    Ok(Answer::fail(error, error.number()))
}

/// `WinVerifyTrust(ウィンドウ, 動作, WINTRUST_DATA)`。
#[derive(Clone, Copy, Debug)]
pub struct WinVerifyTrust;

impl Operation for WinVerifyTrust {
    type State<'a> = Box<dyn Verifier + 'a>;
    type Args = (Hwnd, Va, Va);
    type Ask = ReadWhole;
    type Next = Waiting;

    fn start(mut state: Self::State<'_>, (_, action, given): (Hwnd, Va, Va)) -> Result<Step<ReadWhole, Waiting>, Halt> {
        let state = state.as_mut();
        if refuse_fault(guest(state.blocks()).words::<4>(action), WintrustCase::UnreadablePointer)? != GENERIC_VERIFY_V2 {
            return Err(refused(WintrustCase::UnreadAction));
        }
        let word = state.word();
        let request = data(word, &bytes(state, given, data_size(word))?).ok_or(refused(WintrustCase::UnreadData))?;
        let out = HandleOut::field(word, state_at(word, given.get()).map(Va::new).ok_or(refused(WintrustCase::UnreadablePointer))?);
        if request.size != data_size(word) {
            return Err(refused(WintrustCase::UnreadData));
        }
        if request.action == CLOSE {
            return close(state, request, out).map(Step::Done);
        }
        let measured = [request.policy, request.sip, request.url] == [0; 3]
            && [request.revocation, request.context] == [0; 2]
            && request.ui == NO_UI
            && request.choice == FILE_CHOICE
            && request.flags == CACHE_ONLY;
        if !measured || (request.action != 0 && request.action != VERIFY) {
            return Err(refused(WintrustCase::UnreadData));
        }
        let info = file_info(word, &bytes(state, address(request.file)?, file_size(word))?).ok_or(refused(WintrustCase::UnreadData))?;
        if info.size != file_size(word) || info.handle != 0 || info.subject != 0 {
            return Err(refused(WintrustCase::UnreadData));
        }
        let Ok((path, _)) = read_path(state.names().as_mut(), address(info.path)?, Chars::Wide)? else { return Err(refused(WintrustCase::UnopenableFile)) };
        Ok(Step::Ask(ReadWhole { path, writers: Writers::Allowed }, Waiting { handle: (request.action == VERIFY).then_some(out) }))
    }

    fn resume(mut state: Self::State<'_>, waiting: Waiting, read: Result<Vec<u8>, Unread>) -> Result<Step<ReadWhole, Waiting>, Halt> {
        conclude(state.as_mut(), read, waiting).map(Step::Done)
    }
}
