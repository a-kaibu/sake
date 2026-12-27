//! WinVerifyTrust。値は Windows 実機 (guest/wintrust.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, Dll, api, unsupported};
use sake::win::args::Hwnd;
use sake_crypt32_core::trust;
use sake_kernel32_core::word::Word;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::env::abi::{self, Guest};
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted, Writers, read_whole};
use sake_kernel32::file::answer_whole;
use sake_kernel32::folders::{Chars, Named, read_path_in};
use sake::win::leaf::{Finished, called};
use sake::win::{Answered, Pending, Reply, Whole, state};
use sake_crypt32_core::authenticode::{self, Status};
use sake_save::Save;

use super::cases::WintrustCase;
use super::{TABLES, Wintrust};

/// 署名を検証する関数。
pub static APIS: [Api; 1] = [api!(Wintrust, "WinVerifyTrust", portable verify_trust)];

const API: &str = "WinVerifyTrust";
/// WINTRUST_ACTION_GENERIC_VERIFY_V2。
const GENERIC_VERIFY_V2: [u32; 4] = [0x00aa_c56b, 0x11d0_cd44, 0xc000_c28c, 0xee95_c24f];
/// WTD_UI_NONE。
const NO_UI: u32 = 2;
/// WTD_CHOICE_FILE。
const FILE_CHOICE: u32 = 1;
/// WTD_STATEACTION_VERIFY と WTD_STATEACTION_CLOSE。
const VERIFY: u32 = 1;
const CLOSE: u32 = 2;
/// WTD_CACHE_ONLY_URL_RETRIEVAL。
const CACHE_ONLY: u32 = 0x1000;
/// 読んでいるファイルを待つ WinVerifyTrust。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Waiting {
    /// 呼ばれた関数の行。
    #[save(1)]
    api: &'static Api,
    /// 状態のハンドルを書く番地。作らなければ 0。
    #[save(2)]
    state_at: u32,
}

const fn width(ctx: &Ctx<'_, '_, Wintrust>) -> Word {
    if ctx.view().is_wide() { Word::Wide } else { Word::Narrow }
}

fn bytes(ctx: &mut Ctx<'_, '_, Wintrust>, at: Va, len: u32) -> Result<Vec<u8>, End> {
    match abi::read_vec(ctx.process(), ctx.env(), at, sake::guest::host_len(len)).or_fault()? {
        Ok(bytes) => Ok(bytes),
        Err(_) => Err(unsupported(API, WintrustCase::UnreadablePointer)),
    }
}

/// 構造体の欄の番地。4 GiB から先は読めない。
fn address(pointer: u64) -> Result<Va, End> {
    u32::try_from(pointer).map(Va::new).map_err(|_| unsupported(API, WintrustCase::UnreadablePointer))
}

/// hWVTStateData にハンドルを書く。
fn put(ctx: &mut Ctx<'_, '_, Wintrust>, at: u32, value: u32) -> Result<(), End> {
    let wide = u64::from(value).to_le_bytes();
    let size = sake::guest::host_len(width(ctx).size());
    let written = wide.get(..size).ok_or(state("ハンドルの幅"))?;
    match abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), written).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(unsupported(API, WintrustCase::UnwritableOut)),
    }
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

/// 判定の後に読み込まれている DLL の組。鎖をたどらなかった判定、たどって信頼できなかった判定、信頼できた判定で違う。
const fn deed_of(status: Status, chained: bool) -> Deed {
    match (status, chained) {
        (Status::Trusted, _) => Deed::TrustAccepted,
        (Status::NoSignature | Status::UnknownForm | Status::BadDigest | Status::BadCertificate | Status::UntrustedRoot, true) => Deed::TrustSigned,
        (Status::NoSignature | Status::UnknownForm | Status::BadDigest | Status::BadCertificate | Status::UntrustedRoot, false) => Deed::TrustUnsigned,
    }
}

/// `error` を戻り値にする。失敗は最後のエラーにも書く。状態を作る呼び出しならハンドルを渡す。
fn conclude(ctx: &mut Ctx<'_, '_, Wintrust>, error: WinError, state_at: u32) -> Result<Answered, End> {
    if state_at != 0 {
        let handle = ctx.heap_alloc(8)?.ok_or(unsupported(API, WintrustCase::HeapExhausted))?;
        ctx.dll_mut().states.insert(handle, 1);
        put(ctx, state_at, handle)?;
    }
    Ok(Answered { value: error.number(), error })
}

/// 読んだ中身 `file` から答える。
fn answer(ctx: &mut Ctx<'_, '_, Wintrust>, file: &[u8], waiting: Waiting) -> Result<Answered, End> {
    let now = sake::win::kernel32::stat::file_time(&mut ctx.base());
    let judged = authenticode::judge(file, now).ok_or(unsupported(API, WintrustCase::UnreadSignature))?;
    ctx.parts().1.deeds.mark(deed_of(judged.status, judged.chained));
    conclude(ctx, error_of(judged.status), waiting.state_at)
}

fn verify_trust(ctx: &mut Ctx<'_, '_, Wintrust>, (_window, action, data): (Hwnd, Va, Va)) -> Result<Reply, End> {
    let guid: Vec<u8> = GENERIC_VERIFY_V2.iter().flat_map(|word| word.to_le_bytes()).collect();
    if bytes(ctx, action, 16)? != guid {
        return Err(unsupported(API, WintrustCase::UnreadAction));
    }
    let word = width(ctx);
    let given = bytes(ctx, data, trust::data_size(word))?;
    let request = trust::data(word, &given).ok_or(unsupported(API, WintrustCase::UnreadData))?;
    let state_at = trust::state_at(word, data.get()).ok_or(unsupported(API, WintrustCase::UnreadablePointer))?;
    if request.size != trust::data_size(word) {
        return Err(unsupported(API, WintrustCase::UnreadData));
    }
    if request.action == CLOSE {
        if request.state != 0 {
            let handle = u32::try_from(request.state).map_err(|_| unsupported(API, WintrustCase::UnknownState))?;
            if ctx.dll_mut().states.remove(&handle).is_none() || !ctx.heap_free(handle) {
                return Err(unsupported(API, WintrustCase::UnknownState));
            }
            put(ctx, state_at, 0)?;
        }
        return Ok(Reply::Return(0));
    }
    let measured = [request.policy, request.sip, request.url] == [0; 3]
        && [request.revocation, request.context] == [0; 2]
        && request.ui == NO_UI
        && request.choice == FILE_CHOICE
        && request.flags == CACHE_ONLY;
    if !measured || (request.action != 0 && request.action != VERIFY) {
        return Err(unsupported(API, WintrustCase::UnreadData));
    }
    let given = bytes(ctx, address(request.file)?, trust::file_size(word))?;
    let info = trust::file_info(word, &given).ok_or(unsupported(API, WintrustCase::UnreadData))?;
    if info.size != trust::file_size(word) || info.handle != 0 || info.subject != 0 {
        return Err(unsupported(API, WintrustCase::UnreadData));
    }
    let name = address(info.path)?.get();
    let path = match read_path_in(&mut ctx.base(), API, name, Chars::Wide)? {
        Named::Path(path) => path,
        Named::Fail(_) => return Err(unsupported(API, WintrustCase::UnopenableFile)),
        Named::Raise(reply) => return Ok(reply),
    };
    let waiting = Waiting { api: called(TABLES, API)?, state_at: if request.action == VERIFY { state_at } else { 0 } };
    let answered = match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().reads.insert(io, waiting);
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Wintrust), answer: None }));
        }
        Ok(Started::Missing) => conclude(ctx, WinError::CRYPT_FILE_ERROR, waiting.state_at)?,
        Ok(Started::Empty) => conclude(ctx, WinError::TRUST_SUBJECT_FORM_UNKNOWN, waiting.state_at)?,
        Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => {
            return Err(unsupported(API, WintrustCase::UnopenableFile));
        }
    };
    ctx.fail(answered.error, answered.value)
}

/// ファイルを読み終えた WinVerifyTrust の答え。
pub(super) fn settled(ctx: &mut Ctx<'_, '_, Wintrust>, finished: Finished<'_>) -> Result<Answered, End> {
    let waiting = ctx.dll_mut().reads.remove(&finished.io).ok_or(state("登録の無い wintrust の読み込み"))?;
    let name = waiting.api.name;
    let ends = (state("wintrust が読んでいるファイルが表に無い"), unsupported(name, WintrustCase::UnopenableFile));
    answer_whole(ctx, finished, ends, |ctx, bytes| answer(ctx, bytes, waiting))
}
