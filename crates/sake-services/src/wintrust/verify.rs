//! WinVerifyTrust。値は Windows 実機 (guest/wintrust.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, Dll, api, unsupported};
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
pub static APIS: [Api; 1] = [api!(Wintrust, "WinVerifyTrust", verify_trust)];

const API: &str = "WinVerifyTrust";
/// WINTRUST_ACTION_GENERIC_VERIFY_V2。
const GENERIC_VERIFY_V2: [u32; 4] = [0x00aa_c56b, 0x11d0_cd44, 0xc000_c28c, 0xee95_c24f];
/// WINTRUST_DATA の大きさ (pSignatureSettings の無い形)。
const DATA_SIZE: u32 = 48;
/// WINTRUST_FILE_INFO の大きさ。
const FILE_SIZE: u32 = 16;
/// WTD_UI_NONE。
const NO_UI: u32 = 2;
/// WTD_CHOICE_FILE。
const FILE_CHOICE: u32 = 1;
/// WTD_STATEACTION_VERIFY と WTD_STATEACTION_CLOSE。
const VERIFY: u32 = 1;
const CLOSE: u32 = 2;
/// WTD_CACHE_ONLY_URL_RETRIEVAL。
const CACHE_ONLY: u32 = 0x1000;
/// WINTRUST_DATA の hWVTStateData の位置。
const STATE_AT: u32 = 32;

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

fn words<const N: usize>(ctx: &mut Ctx<'_, '_, Wintrust>, at: Va) -> Result<[u32; N], End> {
    match abi::read_value::<[u32; N]>(ctx.process(), ctx.env(), at).or_fault()? {
        Ok(words) => Ok(words),
        Err(_) => Err(unsupported(API, WintrustCase::UnreadablePointer)),
    }
}

fn put(ctx: &mut Ctx<'_, '_, Wintrust>, at: u32, value: u32) -> Result<(), End> {
    match abi::write_u32(ctx.process(), ctx.env(), Va::new(at), value).or_fault()? {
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

fn verify_trust(ctx: &mut Ctx<'_, '_, Wintrust>, (_window, action, data): (Va, Va, Va)) -> Result<Reply, End> {
    if words::<4>(ctx, action)? != GENERIC_VERIFY_V2 {
        return Err(unsupported(API, WintrustCase::UnreadAction));
    }
    let [size, policy, sip, ui, revocation, choice, file, action, handle, url, flags, context] = words::<12>(ctx, data)?;
    let state_at = data.get().checked_add(STATE_AT).ok_or(unsupported(API, WintrustCase::UnreadablePointer))?;
    if size != DATA_SIZE {
        return Err(unsupported(API, WintrustCase::UnreadData));
    }
    if action == CLOSE {
        if handle != 0 {
            if ctx.dll_mut().states.remove(&handle).is_none() || !ctx.heap_free(handle) {
                return Err(unsupported(API, WintrustCase::UnknownState));
            }
            put(ctx, state_at, 0)?;
        }
        return Ok(Reply::Return(0));
    }
    let measured = [policy, sip, revocation, url, context] == [0; 5] && ui == NO_UI && choice == FILE_CHOICE && flags == CACHE_ONLY;
    if !measured || (action != 0 && action != VERIFY) {
        return Err(unsupported(API, WintrustCase::UnreadData));
    }
    let [info_size, name, opened, subject] = words::<4>(ctx, Va::new(file))?;
    if info_size != FILE_SIZE || opened != 0 || subject != 0 {
        return Err(unsupported(API, WintrustCase::UnreadData));
    }
    let path = match read_path_in(&mut ctx.base(), API, name, Chars::Wide)? {
        Named::Path(path) => path,
        Named::Fail(_) => return Err(unsupported(API, WintrustCase::UnopenableFile)),
        Named::Raise(reply) => return Ok(reply),
    };
    let waiting = Waiting { api: called(TABLES, API)?, state_at: if action == VERIFY { state_at } else { 0 } };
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
