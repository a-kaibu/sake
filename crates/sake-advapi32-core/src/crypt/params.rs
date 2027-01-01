//! 鍵の項目の CryptGetKeyParam と CryptSetKeyParam。答えの表は guest/cryptrc4.golden・guest/cryptrsa.golden・
//! guest/cryptaes.golden (Windows 実機)。

use sake_winapi::args::{Flags, Hcrypt, InfoClass};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::state::{AnyKey, Symmetric};
use super::{Crypto, Receiver, Stop, TRUE, finish, unmeasured};
use crate::aes_key::{AesKey, BLOCK, Mode};
use crate::cases::Advapi32Case;
use crate::key::{KP_ALGID, KP_BLOCKLEN, KP_KEYLEN, KP_PERMISSIONS, KP_SALT, PERMISSIONS, PERMIT_EXPORT, Param};

/// KP_IV。
const KP_IV: u32 = 1;
/// KP_PADDING。
const KP_PADDING: u32 = 3;
/// KP_MODE。
const KP_MODE: u32 = 4;
/// AES の鍵が NTE_BAD_KEY で断ると測った項目。
const KP_BAD_KEY: u32 = 0x13;
/// AES の鍵が NTE_BAD_TYPE で断ると測った項目。
const KP_BAD_TYPES: [u32; 2] = [0x0B, 0x1000];
/// PKCS5_PADDING。
const PKCS5_PADDING: u32 = 1;

/// AES の鍵の項目 `which` の値。
fn aes_param(key: &AesKey, which: u32) -> Param {
    let number = |value: u32| Param::Value(value.to_le_bytes().to_vec());
    match which {
        KP_IV => Param::Value(key.iv().to_vec()),
        KP_SALT => Param::Value(Vec::new()),
        KP_PADDING => number(PKCS5_PADDING),
        KP_MODE => number(key.mode().id()),
        KP_PERMISSIONS => number(if key.exportable() { PERMISSIONS | PERMIT_EXPORT } else { PERMISSIONS }),
        KP_ALGID => number(key.bits().id()),
        KP_BLOCKLEN => number(128),
        KP_KEYLEN => number(u32::from(key.bits().bytes()).wrapping_mul(8)),
        _ if KP_BAD_TYPES.contains(&which) => Param::BadType,
        KP_BAD_KEY => Param::BadKey,
        _ => Param::Unmeasured,
    }
}

/// `CryptGetKeyParam(鍵, 項目, 受け取り先, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない鍵と、測っていない項目
/// - 後: 項目の値を受け取り先へ渡す。大きさの NULL は ERROR_INVALID_PARAMETER、0 でない旗は NTE_BAD_FLAGS、知らない項目は
///   NTE_BAD_TYPE、その鍵に無い項目は NTE_NOT_FOUND か NTE_BAD_KEY で FALSE @test(parameters_refuse_in_order) @test(sake::guests cryptrc4::the_default_host_matches_windows) @test(sake::guests cryptaes::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読み書きできない番地。
pub fn crypt_get_key_param(mut crypto: Crypto<'_>, args: (Hcrypt, InfoClass, Va, Va, Flags)) -> Result<Answer, Halt> {
    finish(get(&mut crypto, args))
}

/// [`crypt_get_key_param`] の中身。
fn get(crypto: &mut Crypto<'_>, (key, which, data, size, flags): (Hcrypt, InfoClass, Va, Va, Flags)) -> Result<Answer, Stop> {
    let param = match crypto.state.key(key)? {
        AnyKey::Symmetric(Symmetric::Rc4(key)) => key.param(which.0),
        AnyKey::Symmetric(Symmetric::Aes(key)) => aes_param(key, which.0),
        AnyKey::Public(key) => key.param(which.0),
        AnyKey::Private(key) => key.param(which.0),
    };
    if size.get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    if flags.0 != 0 {
        return Err(Stop::Told(WinError::BAD_FLAGS));
    }
    match param {
        Param::Value(value) => crypto.deliver(Receiver { data, size }, &value),
        Param::BadType => Err(Stop::Told(WinError::BAD_TYPE)),
        Param::BadKey => Err(Stop::Told(WinError::BAD_KEY)),
        Param::NotFound => Err(Stop::Told(WinError::NTE_NOT_FOUND)),
        Param::Unmeasured => Err(unmeasured(Advapi32Case::OtherKeyParam)),
    }
}

/// `CryptSetKeyParam(鍵, 項目, 値, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない鍵、AES でない鍵、測っていない項目と値
/// - 後: 値の NULL は ERROR_INVALID_PARAMETER、0 でない旗は NTE_BAD_FLAGS、知らない項目は NTE_BAD_TYPE。KP_IV は初期の並び、
///   KP_MODE は CBC・ECB・CFB を変えて TRUE (最後のエラーは変えない)。OFB は ERROR_INTERNAL_ERROR、5 と 6 は NTE_BAD_DATA。
///   KP_PADDING は PKCS5 だけが通り、2 と 3 は NTE_BAD_DATA @test(sake::guests cryptaes::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、読めない番地。
pub fn crypt_set_key_param(mut crypto: Crypto<'_>, args: (Hcrypt, InfoClass, Va, Flags)) -> Result<Answer, Halt> {
    finish(set(&mut crypto, args))
}

/// [`crypt_set_key_param`] の中身。
fn set(crypto: &mut Crypto<'_>, (key, which, data, flags): (Hcrypt, InfoClass, Va, Flags)) -> Result<Answer, Stop> {
    if !matches!(crypto.state.symmetric(key)?.1, Symmetric::Aes(_)) {
        return Err(unmeasured(Advapi32Case::OtherKeySetting));
    }
    if data.get() == 0 {
        return Err(Stop::Told(WinError::INVALID_PARAMETER));
    }
    if flags.0 != 0 {
        return Err(Stop::Told(WinError::BAD_FLAGS));
    }
    let change = match which.0 {
        KP_IV => {
            let mut iv = [0; BLOCK];
            iv.copy_from_slice(&crypto.bytes(data, 16)?);
            Change::Iv(iv)
        }
        KP_MODE => match crypto.word(data)? {
            1 => Change::Mode(Mode::Cbc),
            2 => Change::Mode(Mode::Ecb),
            4 => Change::Mode(Mode::Cfb),
            3 => return Err(Stop::Told(WinError::INTERNAL_ERROR)),
            5 | 6 => return Err(Stop::Told(WinError::BAD_DATA)),
            _ => return Err(unmeasured(Advapi32Case::OtherKeySetting)),
        },
        KP_PADDING => match crypto.word(data)? {
            PKCS5_PADDING => Change::Nothing,
            2 | 3 => return Err(Stop::Told(WinError::BAD_DATA)),
            _ => return Err(unmeasured(Advapi32Case::OtherKeySetting)),
        },
        0x1000 => return Err(Stop::Told(WinError::BAD_TYPE)),
        _ => return Err(unmeasured(Advapi32Case::OtherKeySetting)),
    };
    let Symmetric::Aes(key) = crypto.state.symmetric(key)?.1 else {
        return Err(unmeasured(Advapi32Case::OtherKeySetting));
    };
    match change {
        Change::Iv(iv) => key.set_iv(iv),
        Change::Mode(mode) => key.set_mode(mode),
        Change::Nothing => {}
    }
    Ok(Answer::new(TRUE))
}

/// [`set`] の読んだ、鍵への変更。
enum Change {
    /// 初期の並び。
    Iv([u8; BLOCK]),
    /// 連鎖のしかた。
    Mode(Mode),
    /// 今の値のまま。
    Nothing,
}
