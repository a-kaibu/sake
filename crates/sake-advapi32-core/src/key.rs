//! 暗号のサービスの RC4 の鍵: `CryptDeriveKey`・`CryptEncrypt`・`CryptDecrypt`・`CryptGetKeyParam` の引数の確かめと暗号の列。
//!
//! 全て Windows 実機 (guest/cryptrc4.golden) で、PROV_RSA_FULL の CRYPT_VERIFYCONTEXT の提供者で測った。
//! - 鍵の長さは旗の上位 16 ビット (0 は 128) で、40 から 128 の 8 の倍数だけが通る。鍵はハッシュの値の初めの分。
//! - 塩は 11 バイト。CRYPT_CREATE_SALT ならハッシュの値の続き (尽きた所は 0)、40 ビットで CRYPT_NO_SALT が無ければ 0、
//!   他は無し。暗号の列の鍵は「鍵と塩」の並び。
//! - 最後の塊 (`Final`) は列を始めに戻す。受け取り先が足りない暗号化も戻すが、ハッシュが終わっていて断る暗号化は戻さない。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

#[cfg(test)]
mod tests;

/// CALG_RC4。
pub const CALG_RC4: u32 = 0x6801;
/// CALG_MD5 (鍵のアルゴリズムとしては NTE_BAD_ALGID)。
const CALG_MD5: u32 = 0x8003;
/// CRYPT_EXPORTABLE。
const EXPORTABLE: u32 = 1;
/// CRYPT_CREATE_SALT。
const CREATE_SALT: u32 = 4;
/// CRYPT_NO_SALT。
const NO_SALT: u32 = 0x10;
/// 断ると測った下位の旗 (CRYPT_USER_PROTECTED と意味の無い 0x100)。
const REFUSED_FLAGS: [u32; 2] = [2, 0x100];
/// CRYPT_OAEP (RC4 では何も変えない)。
const OAEP: u32 = 0x40;
/// 暗号化と復号で断ると測った旗。
const REFUSED_CIPHER_FLAG: u32 = 0x1234;
/// 塩の長さ (バイト)。
const SALT: usize = 11;
/// 鍵の長さの旗の無いときの長さ (ビット)。
const DEFAULT_BITS: u32 = 128;
/// 通る鍵の長さ (ビット) の下端と上端。
const BITS: core::ops::RangeInclusive<u32> = 40..=128;
/// KP_SALT・KP_PERMISSIONS・KP_ALGID・KP_BLOCKLEN・KP_KEYLEN。
pub(crate) const KP_SALT: u32 = 2;
pub(crate) const KP_PERMISSIONS: u32 = 6;
pub(crate) const KP_ALGID: u32 = 7;
pub(crate) const KP_BLOCKLEN: u32 = 8;
pub(crate) const KP_KEYLEN: u32 = 9;
/// 測った、どの鍵の項目でもない番号。
const KP_UNKNOWN: u32 = 0x1000;
/// 取り出せない鍵の許可。CRYPT_EXPORT (4) を足すと取り出せる鍵の許可。
pub(crate) const PERMISSIONS: u32 = 0x3B;
pub(crate) const PERMIT_EXPORT: u32 = 4;

/// 断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// NTE_BAD_ALGID。
    Algorithm,
    /// NTE_BAD_FLAGS。
    Flags,
    /// NTE_BAD_TYPE (公開鍵の並びの種類)。
    Type,
    /// NTE_BAD_VER。
    Version,
    /// NTE_BAD_DATA。
    Data,
    /// NTE_BAD_LEN。
    Length,
    /// NTE_BAD_KEY_STATE。
    KeyState,
    /// ERROR_INVALID_PARAMETER (法以上の値の署名)。
    Range,
    /// Windows の答えを測っていない組。
    Unmeasured,
}

/// `CryptDeriveKey` の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 鍵のアルゴリズム。
    pub algorithm: u32,
    /// 旗 (上位 16 ビットは鍵の長さ)。
    pub flags: u32,
}

/// 塩の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Salt {
    /// 塩の無い鍵。
    None,
    /// 0 の塩。
    Zeros,
    /// ハッシュの値の続き。
    Digest,
}

/// 作る鍵の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 鍵の長さ (バイト)。
    length: u8,
    /// 塩の作り方。
    salt: Salt,
    /// 取り出せるか。
    exportable: bool,
}

impl Request {
    /// 作る鍵の形。
    ///
    /// # 契約
    /// - 拒む: CALG_RC4 でないアルゴリズム (0 と CALG_MD5 は [`Refused::Algorithm`]、他は測っていない)、通らない長さと
    ///   CRYPT_USER_PROTECTED・0x100 は [`Refused::Flags`]、他の旗は測っていない
    /// - 後: 冒頭の「鍵の長さ」と「塩」の条件 @test(shapes_follow_the_flags)
    ///
    /// 篩型で絞らない: ゲストの値はどれでも (比べるだけ)
    pub fn shape(self) -> Result<Shape, Refused> {
        match self.algorithm {
            CALG_RC4 => {}
            0 | CALG_MD5 => return Err(Refused::Algorithm),
            _ => return Err(Refused::Unmeasured),
        }
        let low = self.flags & 0xFFFF;
        if low & !(EXPORTABLE | CREATE_SALT | NO_SALT) != 0 {
            return Err(if REFUSED_FLAGS.contains(&low) { Refused::Flags } else { Refused::Unmeasured });
        }
        let bits = match self.flags >> 16 {
            0 => DEFAULT_BITS,
            bits => bits,
        };
        if !BITS.contains(&bits) || bits % 8 != 0 {
            return Err(Refused::Flags);
        }
        let salt = if low & CREATE_SALT != 0 {
            Salt::Digest
        } else if bits == *BITS.start() && low & NO_SALT == 0 {
            Salt::Zeros
        } else {
            Salt::None
        };
        let Ok(length) = u8::try_from(bits / 8) else {
            return Err(Refused::Flags);
        };
        Ok(Shape { length, salt, exportable: low & EXPORTABLE != 0 })
    }
}

/// 暗号化と復号の旗の確かめ。
///
/// # 契約
/// - 拒む: 0x1234 は [`Refused::Flags`]、0 と CRYPT_OAEP でない他の旗は測っていない
/// - 後: 0 と CRYPT_OAEP は通る @test(shapes_follow_the_flags)
///
/// 篩型で絞らない: ゲストの値はどれでも (比べるだけ)
pub const fn cipher_flags(flags: u32) -> Result<(), Refused> {
    match flags {
        0 | OAEP => Ok(()),
        REFUSED_CIPHER_FLAG => Err(Refused::Flags),
        _ => Err(Refused::Unmeasured),
    }
}

/// 鍵の項目への答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Param {
    /// この値。
    Value(Vec<u8>),
    /// NTE_BAD_TYPE。
    BadType,
    /// NTE_NOT_FOUND (その鍵に無い項目)。
    NotFound,
    /// 測っていない項目。
    Unmeasured,
}

/// RC4 の列の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Stream {
    /// 並べ替えの表。
    #[save(1)]
    table: [u8; 256],
    /// 一つ目の添字。
    #[save(2)]
    i: u8,
    /// 二つ目の添字。
    #[save(3)]
    j: u8,
}

/// 表の `at` 番目。
fn entry(table: &[u8; 256], at: u8) -> u8 {
    *table.get(usize::from(at)).absent(Absent::PastEnd, &0)
}

impl Stream {
    /// 鍵の並び `key` の列の始め (RC4 の鍵の準備)。
    fn new(key: &[u8]) -> Stream {
        let mut table = [0u8; 256];
        for (slot, value) in table.iter_mut().zip(0..=u8::MAX) {
            *slot = value;
        }
        let mut j = 0u8;
        for (i, byte) in (0..=u8::MAX).zip(key.iter().cycle()) {
            j = j.wrapping_add(entry(&table, i)).wrapping_add(*byte);
            table.swap(usize::from(i), usize::from(j));
        }
        Stream { table, i: 0, j: 0 }
    }

    /// 列の次の値を `data` に重ねる。
    fn apply(&mut self, data: &mut [u8]) {
        for byte in data {
            self.i = self.i.wrapping_add(1);
            self.j = self.j.wrapping_add(entry(&self.table, self.i));
            self.table.swap(usize::from(self.i), usize::from(self.j));
            let at = entry(&self.table, self.i).wrapping_add(entry(&self.table, self.j));
            *byte ^= entry(&self.table, at);
        }
    }
}

/// RC4 の鍵。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Rc4Key {
    /// 鍵と塩の並び。
    #[save(1)]
    material: Vec<u8>,
    /// 塩を除いた鍵の長さ (バイト)。
    #[save(2)]
    length: u8,
    /// 取り出せるか。
    #[save(3)]
    exportable: bool,
    /// 暗号の列。
    #[save(4)]
    stream: Stream,
}

impl Rc4Key {
    /// ハッシュの値 `digest` から形 `shape` の鍵を作る。
    ///
    /// # 契約
    /// - 後: 鍵は `digest` の初めの分、塩は冒頭の条件 @test(salt_follows_the_shape)
    ///
    /// 篩型で絞らない: ハッシュの値はどの長さでも (足りない所は 0)
    #[must_use]
    pub fn derive(shape: Shape, digest: &[u8]) -> Rc4Key {
        let length = usize::from(shape.length);
        let mut material: Vec<u8> = digest.iter().copied().chain(core::iter::repeat(0)).take(length).collect();
        match shape.salt {
            Salt::None => {}
            Salt::Zeros => material.extend([0; SALT]),
            Salt::Digest => material.extend(digest.iter().copied().chain(core::iter::repeat(0)).skip(length).take(SALT)),
        }
        let stream = Stream::new(&material);
        Rc4Key { material, length: shape.length, exportable: shape.exportable, stream }
    }

    /// 項目 `which` の値。
    ///
    /// # 契約
    /// - 後: 種類・塊の長さ (列の暗号は 0)・鍵の長さ (ビット、塩を除く)・塩・許可 @test(salt_follows_the_shape)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub fn param(&self, which: u32) -> Param {
        let number = |value: u32| Param::Value(value.to_le_bytes().to_vec());
        match which {
            KP_SALT => Param::Value(self.material.iter().skip(usize::from(self.length)).copied().collect()),
            KP_PERMISSIONS => number(if self.exportable { PERMISSIONS | PERMIT_EXPORT } else { PERMISSIONS }),
            KP_ALGID => number(CALG_RC4),
            KP_BLOCKLEN => number(0),
            KP_KEYLEN => number(u32::from(self.length).wrapping_mul(8)),
            KP_UNKNOWN => Param::BadType,
            _ => Param::Unmeasured,
        }
    }

    /// 列の次の値を `data` に重ねる (暗号化と復号は同じ)。
    ///
    /// # 契約
    /// - 後: 同じ列の位置でもう一度重ねると元の `data` @test(applying_twice_restores)
    /// - 変える: self
    pub fn apply(&mut self, data: &mut [u8]) {
        self.stream.apply(data);
    }

    /// 列を始めに戻す。
    ///
    /// # 契約
    /// - 後: 作ったときの列の位置 @test(applying_twice_restores)
    /// - 変える: self
    pub fn rewind(&mut self) {
        self.stream = Stream::new(&self.material);
    }
}
