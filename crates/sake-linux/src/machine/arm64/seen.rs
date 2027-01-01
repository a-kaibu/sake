//! Arm64 の CPU に無い、`ptrace` に見えるスレッドの状態。

use crate::machine::Interrupted;

/// 呼び出しの中に居ないことを示す番号 (-1)。
pub(super) const NO_CALL: u32 = u32::MAX;

/// 中断した呼び出しを、やり直す状態に戻したこと。
#[derive(Clone, Copy, Debug)]
pub(super) struct Rewound {
    pub(super) kind: Interrupted,
    /// やり直すときに実行する `svc` の番地。
    pub(super) restart: u64,
}

/// CPU に無い、`ptrace` に見える状態。
#[derive(Clone, Copy, Debug)]
pub(super) struct Seen {
    /// 実行している呼び出しの番号 (`syscallno`)。呼び出しの中に居なければ `NO_CALL`。
    pub(super) number: u32,
    /// 呼び出しに入ったときの x0 (`orig_x0`)。
    pub(super) original: u64,
    /// システムコールの停止の間、向きを置いた x7 の元の値。走り出すときに戻す (停止の間の書き込みは捨てる)。
    pub(super) covered: Option<u64>,
    /// いまの停止で呼び出しの中の x0 を書くと、`orig_x0` も替わるか。
    pub(super) follows: bool,
    /// 一命令ごとに止まるか。
    pub(super) stepping: bool,
    /// 直前の再開が一命令ごとの実行か (`TIF_SINGLESTEP`)。止まっても残る。
    pub(super) armed: bool,
    /// 次の一命令ごとの実行が、命令を実行せずに止まるか (pstate の SS が落ちている)。一命令ごとに `svc` を越えた後がそうで、
    /// 一命令ごとの実行を始め直すか、呼び出しをやり直すか、その停止で、元に戻る。
    pub(super) pending: bool,
    pub(super) rewound: Option<Rewound>,
    /// 追う側が書いた、CPU の持たない pstate のビット (BTYPE・SSBS・DIT・TCO)。
    pub(super) held: u64,
    /// 追う側が書いた FPSIMD の状態の末尾の予約の語。
    pub(super) reserved: [u8; 8],
    /// 追う側が書いた FPSR と FPCR。走るまでは、書いた値のまま読める。
    pub(super) written: Option<[u32; 2]>,
}

impl Default for Seen {
    fn default() -> Seen {
        Seen { number: NO_CALL, original: 0, covered: None, follows: false, stepping: false, armed: false, pending: false, rewound: None, held: 0, reserved: [0; 8], written: None }
    }
}

impl Seen {
    /// 進められる命令の数。一命令ごとに止まるなら 1。走れば、書いた FPSR と FPCR は CPU のものになる。
    pub(super) fn budget(&mut self, left: u64) -> u64 {
        self.written = None;
        if !self.stepping {
            left
        } else if std::mem::take(&mut self.pending) {
            0
        } else {
            left.min(1)
        }
    }

    /// 一命令ごとに止まるか。
    pub(super) const fn stepping(&self) -> bool {
        self.stepping
    }

    /// 呼び出しでない例外でカーネルに入った。
    pub(super) const fn excepted(&mut self) {
        self.number = NO_CALL;
    }

    /// 呼び出しを `restart` の `svc` からやり直せる状態に戻した。
    pub(super) const fn rewind(&mut self, kind: Interrupted, restart: u64) {
        self.rewound = Some(Rewound { kind, restart });
    }

    /// `svc` でカーネルに入った。
    pub(super) const fn called(&mut self, number: u32, x0: u64) {
        self.number = number;
        self.original = x0;
        self.pending = self.stepping;
    }
}
