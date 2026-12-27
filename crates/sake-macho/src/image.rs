//! 置くメモリの言葉: 権限、頁の並び、始めるときのレジスタと入口。

/// 頁の権限。書けて読めない頁や、実行できて読めない頁は Mac の x86-64 に無い (頼んでも何もできない頁になる)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rights {
    /// 何もできない。
    None,
    /// 読むだけ。
    Read,
    /// 読み書き。
    ReadWrite,
    /// 読みと実行。
    ReadExecute,
    /// 読み書きと実行。
    All,
}

/// セグメントの権限のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Masks {
    /// 頼む権限。
    pub now: u32,
    /// 許す上限。
    pub most: u32,
}

impl Rights {
    /// セグメントの頼む権限と、許す上限から。ビットは 1 が読み、2 が書き、4 が実行。
    ///
    /// # 契約
    /// - 後: 両方にある権限。読みが無ければ何もできない @kani(a_right_needs_both_masks_and_reading)
    #[must_use]
    pub const fn of(masks: Masks) -> Self {
        match masks.now & masks.most & 7 {
            1 => Self::Read,
            3 => Self::ReadWrite,
            5 => Self::ReadExecute,
            7 => Self::All,
            _ => Self::None,
        }
    }

    /// 読めるか。
    ///
    /// # 契約
    /// - 後: 読める権限なら真 @kani(a_right_needs_both_masks_and_reading)
    #[must_use]
    pub const fn reads(self) -> bool {
        !matches!(self, Self::None)
    }

    /// 書けるか。
    ///
    /// # 契約
    /// - 後: 書ける権限なら真 @kani(a_right_needs_both_masks_and_reading)
    #[must_use]
    pub const fn writes(self) -> bool {
        matches!(self, Self::ReadWrite | Self::All)
    }

    /// 実行できるか。
    ///
    /// # 契約
    /// - 後: 実行できる権限なら真 @kani(a_right_needs_both_masks_and_reading)
    #[must_use]
    pub const fn executes(self) -> bool {
        matches!(self, Self::ReadExecute | Self::All)
    }
}

/// 一続きの頁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region<'a> {
    /// 始まりの番地 (頁の倍数)。
    pub start: u64,
    /// バイト数 (頁の倍数で、0 でない)。
    pub size: u64,
    /// 権限。
    pub rights: Rights,
    /// 初めの内容。`size` に足りない後ろは 0。
    pub bytes: &'a [u8],
}

impl Region<'_> {
    /// 終わりの番地。
    ///
    /// # 契約
    /// - 後: 範囲のすぐ後の番地 @test(every_image_is_whole_pages_of_its_own)
    #[must_use]
    pub const fn end(&self) -> u64 {
        self.start.saturating_add(self.size)
    }
}

/// `LC_UNIXTHREAD` が決める、始めるときのレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Registers {
    /// RAX・RBX・RCX・RDX・RDI・RSI・RBP・RSP・R8 から R15 まで。RSP は OS が引数を置いた後の値に変わる。
    pub general: [u64; 16],
    /// RFLAGS。利用者に許さないビットは OS が落とす。
    pub flags: u64,
}

/// `LC_MAIN` の入口の呼び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Main {
    /// ファイルが求めるスタックの大きさ (バイト)。0 なら普通の大きさ。
    pub stack_size: u64,
}
