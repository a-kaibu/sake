//! `CryptDeriveKey`: ハッシュの値から RC4 か AES の鍵を作る。答えの表は guest/cryptrc4.golden と guest/cryptaes.golden
//! (Windows 実機)。

use sake_winapi::args::{AlgorithmId, Flags, Hcrypt};
use sake_winapi::error::WinError;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::provider::Suite;
use super::state::{Held, Symmetric};
use super::{Crypto, Stop, finish, refusal};
use crate::aes_key::{AesKey, Bits};
use crate::cases::Advapi32Case;
use crate::key::{Rc4Key, Refused, Request, Shape};

/// 作る鍵の形。
enum Wanted {
    /// RC4 の鍵。
    Rc4(Shape),
    /// AES の鍵。
    Aes(Bits, bool),
}

impl Wanted {
    /// 種類 `suite` の提供者への、アルゴリズム `algorithm` と旗 `flags` の求め。AES は RSA_AES の提供者だけが持つ。
    fn of(suite: Suite, algorithm: u32, flags: u32) -> Result<Wanted, Refused> {
        let Some(bits) = Bits::of(algorithm) else {
            return Request { algorithm, flags }.shape().map(Wanted::Rc4);
        };
        match suite {
            Suite::Aes => bits.exportable(flags).map(|exportable| Wanted::Aes(bits, exportable)),
            Suite::Strong => Err(Refused::Algorithm),
            Suite::Base | Suite::Enhanced => Err(Refused::Unmeasured),
        }
    }
}

/// `CryptDeriveKey(提供者, アルゴリズム, ハッシュ, 旗, 受け取り先)`。
///
/// # 契約
/// - 拒む: 開いていない提供者とハッシュ、[`Request::shape`] と [`Bits::exportable`] の測っていない組
/// - 後: ハッシュを終わらせて (値を取り出して) 鍵のハンドルを書いて TRUE (最後のエラーは変えない)。提供者・ハッシュ・受け取り先の
///   NULL は ERROR_INVALID_PARAMETER で、アルゴリズムと旗の断りは 0 を書いて FALSE @test(a_message_survives_any_cut) @test(sake::guests cryptrc4::the_default_host_matches_windows) @test(sake::guests cryptaes::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、書けない受け取り先。
pub fn crypt_derive_key(crypto: Crypto<'_>, args: (Hcrypt, AlgorithmId, Hcrypt, Flags, WordOut)) -> Result<Answer, Halt> {
    finish(derive(crypto, args))
}

/// [`crypt_derive_key`] の中身。
fn derive(mut crypto: Crypto<'_>, (provider, algorithm, hash, flags, out): (Hcrypt, AlgorithmId, Hcrypt, Flags, WordOut)) -> Result<Answer, Stop> {
    let suite = crypto.state.symmetric_provider(provider)?;
    if out.at().get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    let refused = |crypto: &mut Crypto<'_>, stop: Stop| -> Result<Answer, Stop> {
        if matches!(stop, Stop::Told(_)) {
            crypto.guest.write(out.at(), &out.encoded(0))?;
        }
        Err(stop)
    };
    if let Err(stop) = crypto.state.hash_for(suite, hash) {
        return if stop == Stop::Told(WinError::BAD_UID) { refused(&mut crypto, stop) } else { Err(stop) };
    }
    let wanted = match Wanted::of(suite, algorithm.0, flags.0) {
        Ok(wanted) => wanted,
        Err(reason) => return refused(&mut crypto, refusal(reason, Advapi32Case::OtherKeyAlgorithm)),
    };
    let hashing = crypto.state.hash_for(suite, hash)?;
    let digest = hashing.value();
    let key = match wanted {
        Wanted::Rc4(shape) => Symmetric::Rc4(Box::new(Rc4Key::derive(shape, &digest))),
        Wanted::Aes(bits, exportable) => Symmetric::Aes(AesKey::derive(bits, exportable, (hashing.algorithm().hash(), &digest))),
    };
    crypto.hand_out(out, Held::Key { provider: provider.0, key: Box::new(key) })
}
