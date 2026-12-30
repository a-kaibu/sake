//! mmio の開き方・書く元・知らせの引数・渡す番号。

use sake_save::Save;

#[cfg(kani)]
mod proofs;

/// 渡す初めの HMMIO と、番号の増え方。
const FIRST_MMIO: u32 = 0x0000_F001;
const MMIO_STEP: u32 = 2;

/// 次に渡す HMMIO (初めは 0)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handles(pub u32);

impl Handles {
    /// 次の番号から、渡す HMMIO とその次の番号。
    ///
    /// # 契約
    /// - 拒む: 次の番号が 32 ビットを越えれば `None`
    /// - 後: 初めは [`FIRST_MMIO`]、以後は次の番号。渡す番号は 0 (NULL) にならず、次の番号はそれより大きい @kani(winmm_mmio_handles)
    #[must_use]
    pub const fn issue(self) -> Option<(u32, u32)> {
        let handle = if self.0 == 0 { FIRST_MMIO } else { self.0 };
        match handle.checked_add(MMIO_STEP) {
            Some(after) => Some((handle, after)),
            None => None,
        }
    }

    /// 番号 `handle` が一度渡したものか。
    ///
    /// # 契約
    /// - 後: 初めの番号から次の番号の手前までの、増え方の倍数だけ離れた番号なら真 @kani(winmm_mmio_handles)
    #[must_use]
    pub const fn issued(self, handle: u32) -> bool {
        FIRST_MMIO <= handle && handle < self.0 && handle.wrapping_sub(FIRST_MMIO) & (MMIO_STEP - 1) == 0
    }
}

/// 手続きへの知らせの一つ目の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum First {
    /// 値。
    Value(u32),
    /// mmioSendMessage の呼び手が渡した二つの値 (LPARAM)。二つ目の引数もここに持つ。
    Passed {
        /// 一つ目の値。
        first: u64,
        /// 二つ目の値。
        second: u64,
    },
    /// 0 のバイトの番地。
    Zero,
    /// 開いている関数の名前。
    Name,
}

/// 書くバイトの元。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Source {
    /// ゲストの番地から。
    Guest(u32),
    /// 0 のバイト (塊の詰め物)。
    Zero,
}

impl Source {
    /// 書く元の `by` バイト先。
    ///
    /// # 契約
    /// - 後: 番地は `by` だけ先、0 のバイトはそのまま @kani(winmm_mmio_sources)
    #[must_use]
    pub const fn advanced(self, by: u32) -> Source {
        match self {
            Source::Guest(at) => Source::Guest(at.wrapping_add(by)),
            Source::Zero => Source::Zero,
        }
    }

    /// 手続きの一つ目の引数にする。
    ///
    /// # 契約
    /// - 後: 番地は値、0 のバイトは 0 のバイトの番地 @kani(winmm_mmio_sources)
    #[must_use]
    pub const fn first(self) -> First {
        match self {
            Source::Guest(at) => First::Value(at),
            Source::Zero => First::Zero,
        }
    }
}

/// 名前のファイルの開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Opening {
    /// dwDesiredAccess。
    pub access: u32,
    /// dwShareMode。
    pub share: u32,
    /// 空のファイルを作る (CREATE_ALWAYS)。偽なら在るものを探して開く。
    pub create: bool,
}

impl Opening {
    /// mmioOpen の旗 `flags` の開き方。
    ///
    /// # 契約
    /// - 後: 下の 2 ビットの 0 は読み、1 は書き、他は両方。0x70 の欄の 1 は共有しない、2 は読みだけ、3 は書きだけ、他は両方を許す @kani(winmm_mmio_opening) @test(sake::guests mmioname::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(flags: u32) -> Opening {
        const GENERIC_READ: u32 = 0x8000_0000;
        const GENERIC_WRITE: u32 = 0x4000_0000;
        const SHARE_READ: u32 = 1;
        const SHARE_WRITE: u32 = 2;
        const CREATE: u32 = 0x1000;
        let access = match flags & 3 {
            0 => GENERIC_READ,
            1 => GENERIC_WRITE,
            _ => GENERIC_READ | GENERIC_WRITE,
        };
        let share = match flags & 0x70 {
            0x10 => 0,
            0x20 => SHARE_READ,
            0x30 => SHARE_WRITE,
            _ => SHARE_READ | SHARE_WRITE,
        };
        Opening { access, share, create: flags & CREATE != 0 }
    }
}
