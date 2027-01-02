//! 重複ロードの削減と書き込みの転送が比べる、作用のアクセスの形: 読み出しの番地と幅、書き込みの欄の値、
//! 広い読み出しとその欄。

use crate::ir::{EffectId, Value};

/// 読み出しの作用: 重複した読み出しの削減が比べる番地と幅 (バイト数)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    /// 番地。
    pub addr: Value,
    /// バイト数。
    pub bytes: u32,
}

/// 転送に使う書き込み: 番地とバイト数と、32 ビットの欄ごとの値 (下位から。一語の書き込みは先頭の一つ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written {
    /// 番地。
    pub addr: Value,
    /// バイト数。
    pub bytes: u32,
    /// 32 ビットの欄ごとの書く値 (下位から。先頭の `bytes` / 4 個 (切り上げ) だけが有効)。
    pub lanes: [Value; 4],
}

/// 転送に使う読み出しの形 (一語の読み出しは [`crate::isa::Action::read`] が返す)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wide {
    /// 広い読み出し (一つのアクセスとして読むか失敗する。値は返さず、欄の読み出しが続く)。
    Load {
        /// 番地。
        addr: Value,
        /// バイト数。
        bytes: u32,
    },
    /// 広い読み出しの 32 ビットの欄の読み出し (失敗しない)。
    Lane {
        /// 広い読み出しの作用の番号。
        of: EffectId,
        /// 欄 (下位から)。
        lane: u8,
    },
}
