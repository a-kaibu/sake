//! 提供者を取る CryptAcquireContextA・CryptAcquireContextW、閉じる CryptReleaseContext と、乱数の CryptGenRandom・RtlGenRandom。
//!
//! 答えの表は guest/crypta.golden・guest/cryptw.golden (Windows 実機)。

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::args::{Capacity, Flags, Hcrypt, ProviderType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::text::ascii;

use super::digest::Algorithm;
use super::state::Held;
use super::{Crypto, Stop, TRUE, finish, unmeasured};
use crate::cases::Advapi32Case;
use crate::random::{Drawn, Stream};

#[cfg(test)]
mod tests;

/// PROV_RSA_FULL。
const PROV_RSA_FULL: u32 = 1;
/// PROV_INTEL_SEC (一つの版だけの提供者の種類)。
const PROV_INTEL_SEC: u32 = 22;
/// 提供者の種類の番号の範囲 (1 から MAXPROVTYPE の 999) の次。
const PROVIDER_TYPE_END: u32 = 1000;
/// CRYPT_VERIFYCONTEXT (鍵の入れ物の無い提供者)。
const CRYPT_VERIFYCONTEXT: u32 = 0xF000_0000;
/// 意味の無い旗のビットを CRYPT_VERIFYCONTEXT に足した、測った旗。
const VERIFY_WITH_UNKNOWN: u32 = 0xF000_0001;
/// PROV_RSA_AES。
const PROV_RSA_AES: u32 = 24;
/// CRYPT_VERIFYCONTEXT と CRYPT_SILENT。
const VERIFY_SILENT: u32 = 0xF000_0040;
/// CryptReleaseContext の、測った 0 でない旗。
const RELEASE_FLAG: u32 = 1;
/// 提供者の名前の長さの上限 (MAX_PATH)。
const NAME_LIMIT: usize = 260;

/// 開いた提供者の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Suite {
    /// PROV_RSA_FULL の既定の提供者 (Microsoft Strong Cryptographic Provider)。
    Strong,
    /// Microsoft Base Cryptographic Provider v1.0。
    Base,
    /// Microsoft Enhanced Cryptographic Provider v1.0。
    Enhanced,
    /// Microsoft Enhanced RSA and AES Cryptographic Provider。
    Aes,
}

impl Suite {
    /// ALG_ID `algorithm`・`bits` ビットの公開鍵を、この提供者が長すぎると断るか。
    ///
    /// # 契約
    /// - 後: Base の提供者の 1024 ビットより長い鍵交換の鍵 @kani(advapi_crypt_suites) @test(sake::guests cryptaessig::the_default_host_matches_windows)
    pub(super) const fn too_long(self, algorithm: u32, bits: u32) -> bool {
        matches!(self, Suite::Base) && algorithm == CALG_RSA_KEYX && bits > BASE_EXCHANGE_BITS
    }

    /// ハッシュ `algorithm` を持つか。
    ///
    /// # 契約
    /// - 後: MD5 と SHA-1 はどれも、SHA-2 は RSA_AES の提供者だけ @kani(advapi_crypt_suites) @test(sake::guests cryptsha2::the_default_host_matches_windows)
    pub(super) const fn hashes(self, algorithm: Algorithm) -> bool {
        match algorithm {
            Algorithm::Md5 | Algorithm::Sha1 => true,
            Algorithm::Sha256 | Algorithm::Sha384 | Algorithm::Sha512 => matches!(self, Suite::Aes),
        }
    }
}

/// 機械にある提供者の名前と種類。
const INSTALLED: [(&[u8], Suite); 4] = [
    (b"Microsoft Strong Cryptographic Provider", Suite::Strong),
    (b"Microsoft Base Cryptographic Provider v1.0", Suite::Base),
    (b"Microsoft Enhanced Cryptographic Provider v1.0", Suite::Enhanced),
    (b"Microsoft Enhanced RSA and AES Cryptographic Provider", Suite::Aes),
];

/// CALG_RSA_KEYX (鍵交換の公開鍵)。
const CALG_RSA_KEYX: u32 = 0xA400;
/// Base の提供者が持てる鍵交換の鍵のビット数。
const BASE_EXCHANGE_BITS: u32 = 1024;

/// 提供者の名前の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Name {
    /// NULL (種類の既定の提供者)。
    Default,
    /// `Intel Hardware Cryptographic Service Provider` (機械に無い)。
    Intel,
    /// 機械に無い、測った他の名前。
    Absent,
    /// 機械にある提供者の名前。
    Installed(Suite),
}

impl Name {
    /// 名前 `name` の種類。
    ///
    /// # 契約
    /// - 拒む: 測っていない名前なら `None` (機械に登録があるかを測っていない)
    /// - 後: 測った名前の種類。機械にある提供者の名前は大文字と小文字を区別しない @test(sake::guests cryptw::the_default_host_matches_windows) @test(sake::guests cryptsha2::the_default_host_matches_windows)
    fn of(name: &[u8]) -> Option<Name> {
        match name {
            b"Intel Hardware Cryptographic Service Provider" => Some(Name::Intel),
            b"No Such Provider" => Some(Name::Absent),
            _ => INSTALLED.iter().find(|(installed, _)| name.eq_ignore_ascii_case(installed)).map(|&(_, suite)| Name::Installed(suite)),
        }
    }
}

/// 提供者を取る求めへの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// この種類の提供者を開く。
    Open(Suite),
    /// この最後のエラーで FALSE (受け取り先は変えない)。
    Refuse(WinError),
    /// 知らない旗: 受け取り先に 0 を書いて NTE_BAD_FLAGS で FALSE。
    BadFlags,
}

/// 名前 `name`・種類 `kind`・旗 `flags` の、鍵の入れ物の名前の無い求めへの答え。
///
/// # 契約
/// - 拒む: 測っていない組なら `None` (旗 0 の既定の提供者は、鍵の入れ物が機械の状態を変える)
/// - 後: 名前の無い PROV_RSA_FULL と PROV_RSA_AES の CRYPT_VERIFYCONTEXT (CRYPT_SILENT を足しても) と、機械にある名前とその種類の組は開く。測った名前と種類の食い違いは NTE_PROV_TYPE_NO_MATCH。種類 0 と 999 より上は NTE_BAD_PROV_TYPE、名前の無い PROV_INTEL_SEC は NTE_PROV_TYPE_NOT_DEF、無い名前は NTE_KEYSET_NOT_DEF、旗 0xF0000001 は `BadFlags` @kani(advapi_crypt_verdicts) @test(sake::guests cryptw::the_default_host_matches_windows)
pub(super) const fn verdict(name: Name, kind: u32, flags: u32) -> Option<Verdict> {
    match (name, kind, flags) {
        (Name::Default, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT | VERIFY_SILENT) => Some(Verdict::Open(Suite::Strong)),
        (Name::Default, PROV_RSA_AES, CRYPT_VERIFYCONTEXT | VERIFY_SILENT) | (Name::Installed(Suite::Aes), PROV_RSA_AES, CRYPT_VERIFYCONTEXT) => Some(Verdict::Open(Suite::Aes)),
        (Name::Installed(suite @ (Suite::Strong | Suite::Base | Suite::Enhanced)), PROV_RSA_FULL, CRYPT_VERIFYCONTEXT) => Some(Verdict::Open(suite)),
        (Name::Installed(Suite::Aes), PROV_RSA_FULL, CRYPT_VERIFYCONTEXT) | (Name::Installed(Suite::Base), PROV_RSA_AES, CRYPT_VERIFYCONTEXT) => {
            Some(Verdict::Refuse(WinError::PROV_TYPE_NO_MATCH))
        }
        (Name::Default, PROV_RSA_FULL, VERIFY_WITH_UNKNOWN) => Some(Verdict::BadFlags),
        (Name::Default, PROV_INTEL_SEC, 0 | CRYPT_VERIFYCONTEXT) => Some(Verdict::Refuse(WinError::PROV_TYPE_NOT_DEF)),
        (Name::Default, 0 | PROVIDER_TYPE_END.., CRYPT_VERIFYCONTEXT) => Some(Verdict::Refuse(WinError::BAD_PROV_TYPE)),
        (Name::Intel, PROV_INTEL_SEC, 0 | CRYPT_VERIFYCONTEXT) | (Name::Absent, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT) => {
            Some(Verdict::Refuse(WinError::KEYSET_NOT_DEF))
        }
        _ => None,
    }
}

/// 名前 `name` の提供者を取る。測っていない名前は `None`。
///
/// 名前のある鍵の入れ物は、機械の状態を変えるので扱わない。
fn acquire(crypto: &mut Crypto<'_>, name: Option<Name>, (out, container, kind, flags): (WordOut, Va, ProviderType, Flags)) -> Result<Answer, Stop> {
    let other = || unmeasured(Advapi32Case::OtherCryptProvider);
    let name = name.filter(|_| container.get() == 0).ok_or_else(other)?;
    match verdict(name, kind.0, flags.0).ok_or_else(other)? {
        Verdict::Open(suite) => {
            crypto.hand_out(out, Held::Provider(suite))?;
            Ok(Answer::fail(WinError::SUCCESS, TRUE))
        }
        Verdict::Refuse(error) => Err(Stop::Told(error)),
        Verdict::BadFlags => {
            crypto.guest.write(out.at(), &out.encoded(0))?;
            Err(Stop::Told(WinError::BAD_FLAGS))
        }
    }
}

/// `CryptAcquireContextA(受け取り先, 鍵の入れ物, 提供者, 種類, 旗)`。
///
/// # 契約
/// - 拒む: 読めない名前、機械に無い名前 (W の版だけで測った) と鍵の入れ物、[`verdict`] に無い組
/// - 後: [`verdict`] の答え。開けば新しいハンドルを書いて TRUE で最後のエラーは 0 @test(providers_open_as_the_verdict_says) @test(sake::guests crypta::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、書けない受け取り先。
pub fn crypt_acquire_context_a(mut crypto: Crypto<'_>, (out, container, provider, kind, flags): (WordOut, Va, Va, ProviderType, Flags)) -> Result<Answer, Halt> {
    let name = if provider.get() == 0 {
        Some(Name::Default)
    } else {
        refuse_fault(crypto.guest.c_string(provider, NAME_LIMIT), Advapi32Case::UnreadableArgs)?
            .and_then(|name| Name::of(&name))
            .filter(|name| matches!(name, Name::Installed(_)))
    };
    finish(acquire(&mut crypto, name, (out, container, kind, flags)))
}

/// `CryptAcquireContextW(受け取り先, 鍵の入れ物, 提供者, 種類, 旗)`。
///
/// # 契約
/// - 拒む: 読めない名前、[`Name::of`] の拒む名前、名前のある鍵の入れ物、[`verdict`] に無い組
/// - 後: [`crypt_acquire_context_a`] と同じ @test(providers_open_as_the_verdict_says) @test(sake::guests cryptw::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、書けない受け取り先。
pub fn crypt_acquire_context_w(mut crypto: Crypto<'_>, (out, container, provider, kind, flags): (WordOut, Va, Va, ProviderType, Flags)) -> Result<Answer, Halt> {
    let name = if provider.get() == 0 {
        Some(Name::Default)
    } else {
        refuse_fault(crypto.guest.wide_string(provider, NAME_LIMIT), Advapi32Case::UnreadableArgs)?
            .and_then(|name| ascii(&name))
            .and_then(|name| Name::of(&name))
    };
    finish(acquire(&mut crypto, name, (out, container, kind, flags)))
}

/// `CryptReleaseContext(提供者, 旗)`。
///
/// # 契約
/// - 拒む: 0 と 1 でない旗、開いていない提供者、ハッシュか鍵を閉じていない提供者
/// - 後: 提供者を閉じて TRUE (最後のエラーは変えない)。旗 1 は閉じた上で NTE_BAD_FLAGS で FALSE。NULL は ERROR_INVALID_PARAMETER で FALSE @test(a_provider_closes_once_and_last) @test(sake::guests cryptmd5::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn crypt_release_context(crypto: Crypto<'_>, (provider, flags): (Hcrypt, Flags)) -> Result<Answer, Halt> {
    finish(release(crypto, provider, flags))
}

/// [`crypt_release_context`] の中身。
fn release(crypto: Crypto<'_>, provider: Hcrypt, flags: Flags) -> Result<Answer, Stop> {
    if !matches!(flags.0, 0 | RELEASE_FLAG) {
        return Err(unmeasured(Advapi32Case::CryptFlags));
    }
    crypto.state.provider(provider)?;
    if crypto.state.owns(provider) {
        return Err(unmeasured(Advapi32Case::ReleaseWithOpenObject));
    }
    crypto.state.held.remove(&provider.0);
    crypto.state.containers.remove(&provider.0);
    if flags.0 == RELEASE_FLAG { Err(Stop::Told(WinError::BAD_FLAGS)) } else { Ok(Answer::new(TRUE)) }
}

/// 乱数の並びの次を `buffer` へ `length` バイト書いて TRUE。乱数の番号は書けた後で進める。
fn fill(crypto: &mut Crypto<'_>, length: Capacity, buffer: Va) -> Result<Answer, Stop> {
    if length.0 != 0 {
        let Drawn { bytes, used } = Stream::CryptoApi.draw(crypto.state.randoms, host_len(length.0));
        refuse_fault(crypto.guest.write(buffer, &bytes), Advapi32Case::UnwritableRandom)?;
        crypto.state.randoms = used;
    }
    Ok(Answer::new(TRUE))
}

/// `CryptGenRandom(提供者, 大きさ, 受け取り先)`。
///
/// # 契約
/// - 拒む: 開いていない提供者と、書けない受け取り先
/// - 後: 大きさのバイトの乱数 ([`Stream::CryptoApi`] の並び) を書いて TRUE (大きさ 0 は番地を見ない。最後のエラーは変えない)。NULL の提供者は ERROR_INVALID_PARAMETER で FALSE @test(random_bytes_continue_the_stream) @test(sake::guests cryptw::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn crypt_gen_random(mut crypto: Crypto<'_>, (provider, length, buffer): (Hcrypt, Capacity, Va)) -> Result<Answer, Halt> {
    let open = crypto.state.provider(provider);
    finish(open.and_then(|_| fill(&mut crypto, length, buffer)))
}

/// `RtlGenRandom(受け取り先, 大きさ)` (advapi32 の名前は SystemFunction036)。提供者の無い [`crypt_gen_random`] (7z.exe の暗号化)。
///
/// # 契約
/// - 拒む: 書けない受け取り先
/// - 後: 大きさのバイトの乱数を書いて TRUE (大きさ 0 は番地を見ない。最後のエラーは変えない) @test(random_bytes_continue_the_stream) @test(sake::guests x64shell::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn rtl_gen_random(mut crypto: Crypto<'_>, (buffer, length): (Va, Capacity)) -> Result<Answer, Halt> {
    finish(fill(&mut crypto, length, buffer))
}
