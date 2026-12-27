//! 鍵で署名して確かめる。

use super::properties::Settings;
use super::{Answer, Flagged, NO_KEY, NO_PERMISSION, NcryptKeys, SILENT, Signing, Slot, Verification, refused, security};
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER};
use crate::{Algorithm, InfoForm, Key, Output, Padding};

/// BCRYPT_PAD_PKCS1・BCRYPT_PAD_PSS。
const PKCS1: u32 = 2;
const PSS: u32 = 8;

impl NcryptKeys {
    /// 署名か確かめの padding info を読む形。鍵が RSA で旗が形を言うときだけ読む。
    ///
    /// # 契約
    /// - 後: 仕上げた RSA の鍵と PKCS1 か PSS の旗は、その形。他は読まない @test(the_info_is_read_only_for_a_ready_rsa_key)
    #[must_use]
    pub fn info_form(&self, Flagged { handle, flags }: Flagged) -> InfoForm {
        match self.live.get(&handle) {
            // 旗 0 は NTE_BAD_FLAGS なので読まない。
            Some(Slot::Ready(key)) if key.public().algorithm() == Algorithm::Rsa && flags & !SILENT != 0 => key.public().pad_flags(flags & !SILENT).info_form(),
            _ => InfoForm::Unread,
        }
    }

    /// 署名に乱数の種が要るか (仕上げた、秘密の部分を持つ鍵)。
    ///
    /// # 契約
    /// - 後: 秘密の部分を持つ使える鍵だけ真 @test(keys_match_a_set_model)
    #[must_use]
    pub fn signs(&self, handle: u32) -> bool {
        matches!(self.live.get(&handle), Some(Slot::Ready(Key { secret: Some(_), .. })))
    }

    /// `NCryptSignHash` の答え。`seed` は楕円曲線と PSS の乱数の種。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方 ([`Key::sign`] が拒むものと、秘密の部分の無い楕円曲線の鍵) は `None`
    /// - 後: 署名か、鍵・旗・詰め方の失敗 @test(sake::guests ncryptkey::the_default_host_matches_windows) @test(a_finalized_key_signs_what_it_verifies)
    #[must_use]
    pub fn sign(&self, handle: u32, Signing { padding, flags, hash, room }: Signing, seed: [u8; 32]) -> Option<Answer> {
        let answer = |output, on_key| Some(Answer { output, on_key });
        let Some(slot) = self.live.get(&handle) else { return answer(refused(INVALID_HANDLE, None), false) };
        let key = match slot {
            Slot::Unfinished(started) => return answer(refused(security(started.sign_refusal()), Some(0)), true),
            Slot::Ready(key) => key,
        };
        let flags = flags & !SILENT;
        let flags = match key.public().algorithm() {
            Algorithm::Rsa => match flags {
                0 => return answer(refused(BAD_FLAGS, None), true),
                PKCS1 | PSS if key.secret.is_none() => return answer(refused(NO_KEY, Some(0)), true),
                PKCS1 | PSS => flags,
                _ => return answer(refused(BAD_FLAGS, Some(0)), true),
            },
            Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } => match flags {
                0 | PKCS1 | PSS => {
                    if key.secret.is_none() {
                        // 公開だけの署名の鍵は測っていない。
                        return matches!(key.public().algorithm(), Algorithm::Ecdh { .. }).then(|| Answer { output: refused(NO_KEY, Some(0)), on_key: true });
                    }
                    if padding != Padding::None {
                        return (flags == PKCS1).then(|| Answer { output: refused(INVALID_PARAMETER, Some(0)), on_key: true });
                    }
                    0
                }
                _ => return answer(refused(BAD_FLAGS, Some(0)), true),
            },
        };
        if !self.settings.get(&handle).is_none_or(Settings::may_sign) {
            key.secret.as_ref()?;
            return answer(refused(NO_PERMISSION, Some(0)), true);
        }
        let output = key.sign(padding, key.public().pad_flags(flags), hash, room, seed)?;
        answer(Output { status: security(output.status), ..output }, true)
    }

    /// `NCryptVerifySignature` の答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない使い方 ([`crate::PublicKey::verify`] が拒むものと、padding info の有る楕円曲線の鍵) は `None`
    /// - 後: 署名が合えば 0、合わなければ NTE_BAD_SIGNATURE、鍵・旗・長さの失敗 @test(sake::guests ncryptkey::the_default_host_matches_windows) @test(a_finalized_key_signs_what_it_verifies)
    #[must_use]
    pub fn verify(&self, handle: u32, Verification { padding, flags, hash, signature }: Verification) -> Option<u32> {
        let Some(Slot::Ready(key)) = self.live.get(&handle) else { return Some(INVALID_HANDLE) };
        let public = key.public();
        let flags = flags & !SILENT;
        let flags = match public.algorithm() {
            Algorithm::Rsa if flags == PKCS1 || flags == PSS => flags,
            Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } if matches!(flags, 0 | PKCS1 | PSS) => {
                (padding == Padding::None).then_some(())?;
                0
            }
            Algorithm::Rsa | Algorithm::Ecdsa { .. } | Algorithm::Ecdh { .. } => return Some(BAD_FLAGS),
        };
        public.verify(padding, public.pad_flags(flags), hash, signature).map(security)
    }
}
