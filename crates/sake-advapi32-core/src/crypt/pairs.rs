//! RSA の鍵の組の CryptGenKey・CryptGetUserKey・CryptSignHashA・CryptSignHashW。計算は [`crate::private_key`]。答えの表は
//! guest/cryptgen.golden (Windows 実機)。

use sake_winapi::args::{AlgorithmId, Flags, Hcrypt, InfoClass};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::state::Held;
use super::{Crypto, Receiver, Room, Stop, finish, refusal, unmeasured};
use crate::cases::Advapi32Case;
use crate::private_key::{Denied, Generation, RsaPrivate, Signing, Spec, sign_flags};
use crate::random::Stream;

#[cfg(test)]
mod tests;

/// `CryptGenKey(提供者, アルゴリズム, 旗, 受け取り先)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、[`Generation::plan`] の測っていない組
/// - 後: 鍵の組を提供者の入れ物に置いて (同じ使い道の鍵は入れ替わる) ハンドルを書いて TRUE。最後のエラーはプロセスの最初の
///   成功だけが 0 にする。提供者と受け取り先の NULL は ERROR_INVALID_PARAMETER、断りはその番号で FALSE (受け取り先は変えない)
///   @test(a_signature_verifies_through_every_handle) @test(sake::guests cryptgen::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、書けない受け取り先。
pub fn crypt_gen_key(crypto: Crypto<'_>, args: (Hcrypt, AlgorithmId, Flags, WordOut)) -> Result<Answer, Halt> {
    finish(generate(crypto, args))
}

/// [`crypt_gen_key`] の中身。
fn generate(mut crypto: Crypto<'_>, (provider, algorithm, flags, out): (Hcrypt, AlgorithmId, Flags, WordOut)) -> Result<Answer, Stop> {
    crypto.maker(provider, out)?;
    let plan = (Generation { algorithm: algorithm.0, flags: flags.0 }).plan().map_err(|denied| match denied {
        Denied::Silent => Stop::Told(WinError::SILENT_CONTEXT),
        Denied::Refused(refused) => refusal(refused, Advapi32Case::KeyGeneration),
    })?;
    let seed = Stream::CryptoApi.seed(crypto.state.randoms);
    let key = RsaPrivate::generate(plan, seed.bytes).ok_or_else(|| unmeasured(Advapi32Case::KeyGeneration))?;
    crypto.state.randoms = seed.used;
    *crypto.state.containers.entry(provider.0).or_default().slot(plan.spec) = Some(key.clone());
    crypto.hand_out_first(out, Held::PrivateKey { provider: provider.0, key })
}

/// `CryptGetUserKey(提供者, 鍵の番号, 受け取り先)`。
///
/// # 契約
/// - 拒む: 開いていない提供者
/// - 後: 入れ物の鍵の新しいハンドルを書いて TRUE (最後のエラーは変えない)。提供者と受け取り先の NULL は
///   ERROR_INVALID_PARAMETER、他の番号は NTE_BAD_KEY、鍵が無ければ NTE_NO_KEY で FALSE (受け取り先は変えない)
///   @test(a_signature_verifies_through_every_handle) @test(sake::guests cryptgen::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、書けない受け取り先。
pub fn crypt_get_user_key(crypto: Crypto<'_>, args: (Hcrypt, InfoClass, WordOut)) -> Result<Answer, Halt> {
    finish(user_key(crypto, args))
}

/// [`crypt_get_user_key`] の中身。
fn user_key(mut crypto: Crypto<'_>, (provider, number, out): (Hcrypt, InfoClass, WordOut)) -> Result<Answer, Stop> {
    crypto.maker(provider, out)?;
    let spec = Spec::of(number.0).ok_or(Stop::Told(WinError::BAD_KEY))?;
    let key = crypto.state.contained(provider, spec).ok_or(Stop::Told(WinError::NO_KEY))?;
    crypto.hand_out(out, Held::PrivateKey { provider: provider.0, key })
}

/// 署名の引数。
type Sign = (Hcrypt, InfoClass, Va, Flags, Va, Va);

/// `CryptSignHashA(ハッシュ, 鍵の番号, 説明, 旗, 受け取り先, 大きさ)` と `CryptSignHashW`。説明は NULL だけを受けるので、文字の幅に依らない。
///
/// # 契約
/// - 拒む: 開いていないハッシュ、説明、測っていない旗
/// - 後: ハッシュの提供者の入れ物の鍵の署名を受け取り先へ渡す (書くときだけハッシュを終わらせる)。大きさの NULL は
///   ERROR_INVALID_PARAMETER、他の鍵の番号は NTE_BAD_ALGID、鍵が無ければ NTE_BAD_KEYSET で FALSE
///   @test(a_signature_verifies_through_every_handle) @test(sake::guests cryptgen::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読み書きできない番地。
pub fn crypt_sign_hash(crypto: Crypto<'_>, args: Sign) -> Result<Answer, Halt> {
    finish(sign(crypto, args))
}

/// [`crypt_sign_hash`] の中身。
fn sign(mut crypto: Crypto<'_>, (hash, number, description, flags, signature, size): Sign) -> Result<Answer, Stop> {
    let (provider, hashing) = crypto.state.keyed_hash(hash)?;
    let named = hashing.algorithm().hash();
    if size.get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let unknown = || unmeasured(Advapi32Case::KeyGeneration);
    sign_flags(flags.0).map_err(|refused| refusal(refused, Advapi32Case::KeyGeneration))?;
    let spec = Spec::of(number.0).ok_or(Stop::Told(WinError::BAD_ALGID))?;
    let key = crypto.state.contained(provider, spec).ok_or(Stop::Told(WinError::BAD_KEYSET))?;
    if description.get() != 0 {
        return Err(unmeasured(Advapi32Case::SignatureDescription));
    }
    let need = key.size().and_then(|size| u32::try_from(size).ok()).ok_or_else(unknown)?;
    let room = crypto.room(Receiver { data: signature, size }, need)?;
    if room == Room::Write {
        let (_, hashing) = crypto.state.hash(hash)?;
        let signed = key.sign(Signing { named, digest: &hashing.value(), flags: flags.0 }).map_err(|_| unknown())?;
        crypto.guest.write(signature, &signed)?;
    }
    crypto.sized(size, need, room)
}
