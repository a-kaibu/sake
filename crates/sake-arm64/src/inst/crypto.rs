//! 暗号の命令 (FEAT_AES・PMULL・SHA1・SHA256)。

use crate::state::Vreg;

/// AES の一段の半分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AesOp {
    /// 鍵を足してから、行をずらして置き換える (AESE)。
    Encrypt,
    /// 鍵を足してから、逆に行をずらして逆に置き換える (AESD)。
    Decrypt,
    /// 列を混ぜる (AESMC)。
    Mix,
    /// 列を混ぜるのを戻す (AESIMC)。
    Unmix,
}

/// 三つのレジスタを使う SHA の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sha {
    /// SHA-1 の四段、選ぶ関数 (SHA1C)。
    Choose,
    /// SHA-1 の四段、偶奇の関数 (SHA1P)。
    Parity,
    /// SHA-1 の四段、多数決の関数 (SHA1M)。
    Majority,
    /// SHA-1 の語の並びの前半 (SHA1SU0)。
    Schedule0,
    /// SHA-256 の四段の、a から d (SHA256H)。
    Hash256Low,
    /// SHA-256 の四段の、e から h (SHA256H2)。
    Hash256High,
    /// SHA-256 の語の並びの後半 (SHA256SU1)。
    Schedule256,
}

/// 二つのレジスタを使う SHA の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaPair {
    /// 32 ビットを左へ 30 回す (SHA1H)。
    Rotate,
    /// SHA-1 の語の並びの後半 (SHA1SU1)。
    Schedule1,
    /// SHA-256 の語の並びの前半 (SHA256SU0)。
    Schedule256,
}

/// 暗号の命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crypto {
    /// AES。
    Aes {
        /// 演算。
        op: AesOp,
        /// 書き込み先 (AESE・AESD では状態でもある)。
        rd: Vreg,
        /// 元 (AESE・AESD では鍵)。
        rn: Vreg,
    },
    /// 三つのレジスタの SHA。
    Sha {
        /// 演算。
        op: Sha,
        /// 書き込み先で、一つ目の元。
        rd: Vreg,
        /// 二つ目の元。
        rn: Vreg,
        /// 三つ目の元。
        rm: Vreg,
    },
    /// 二つのレジスタの SHA。
    ShaPair {
        /// 演算。
        op: ShaPair,
        /// 書き込み先で、一つ目の元。
        rd: Vreg,
        /// 元。
        rn: Vreg,
    },
    /// 64 ビットどうしの、桁上がりの無い積 (PMULL・PMULL2 の 1Q)。
    PolyLong {
        /// 元の上半分を使うか。
        high: bool,
        /// 書き込み先。
        rd: Vreg,
        /// 一つ目。
        rn: Vreg,
        /// 二つ目。
        rm: Vreg,
    },
}
