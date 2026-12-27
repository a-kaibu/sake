//! ブロックの先頭の形 (clang の Blocks ABI)。AppKit が持ち続けるブロックは、スタックから写す。

/// 旗の、写しと片付けの関数を持つ印。
const HELPERS: u32 = 1 << 25;
/// 旗の、写さなくてよい (どこにも取り込みの無い、静的な) 印。
const GLOBAL: u32 = 1 << 28;

/// ブロックの先頭で、旗の位置。
pub const FLAGS: u64 = 8;
/// 本体の関数の番地の位置。
pub const INVOKE: u64 = 16;
/// 説明の構造の番地の位置。
pub const DESCRIPTOR: u64 = 24;
/// 説明の構造の中の、ブロックの大きさ・写す関数・片付ける関数の位置。
pub const SIZE: u64 = 8;
/// 写す関数の位置。
pub const COPY: u64 = 16;
/// 片付ける関数の位置。
pub const DISPOSE: u64 = 24;

/// ブロックの旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags(pub u32);

impl Flags {
    /// 持ち続ける前にヒープへ写すか。
    #[must_use]
    pub const fn copied(self) -> bool {
        self.0 & GLOBAL == 0
    }

    /// 写した後に写す関数を呼び、手放す前に片付ける関数を呼ぶか。
    #[must_use]
    pub const fn helpers(self) -> bool {
        self.copied() && self.0 & HELPERS != 0
    }
}

#[cfg(test)]
mod tests;
