//! タスクの呼び合いの段と、戻り値の受け取り方。

use sake_cpu::segmented::SegCpu;
use sake_mem::guest::Va;
use sake_save::Save;

use super::Row;

/// 32 ビットの関数が戻った後の、値の受け取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum AfterFlat {
    /// 値をそのまま返す。
    Plain,
    /// 表の関数の引数と答えの種類の通り。
    Thunk(Row),
    /// ハンドル (ウィンドウ、フォント、アイコン、ブラシ) を 16 ビットの番号にする。
    Handle,
    /// 既定の手続きが書いた構造体を写す (DefWindowProc)。
    Defaulted,
    /// 取り出したメッセージを写す (GetMessage・PeekMessage)。
    Message,
    /// 描画の道具の中身を写す (GetObject)。
    Object,
    /// 文字列の大きさを DX:AX に詰める (GetTextExtent)。
    Extent,
    /// 書体の寸法を写す (GetTextMetrics)。
    Metrics,
    /// DC を返すウィンドウのクラスの形を受け取り、表の関数を呼ぶ (ReleaseDC・EndPaint)。
    ClassStyle(Row),
    /// 手続きの番地を far の番地にする (GetWindowLong・SetWindowLong)。
    Procedure,
    /// モジュールの実体を 16 ビットの実体にする (GetWindowWord)。
    Instance,
    /// `WM_MENUSELECT` のサブメニューのハンドル (GetSubMenu)。覚えて、手続きの呼び出しを続ける。
    Submenu(Procedure),
}

/// 16 ビットの手続きが戻った後の、32 ビットの呼び出し元への値の返し方 (DX:AX と 16 ビットのスタックの写しの番地)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Settle {
    /// DX:AX をそのまま返す。
    Unchanged,
    /// 16 ビットの番号のハンドルを 32 ビットにする。
    Handle,
    /// 手続きが写しで変えた欄を、元の構造体へ写す。
    Written,
    /// 手続きが写しに書いた文字列を写す。
    Filled,
}

/// 手続きを呼んだ 32 ビットの関数の、呼び出しの枠。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Caller {
    /// 戻り先。
    pub ret: u32,
    /// 引数を捨てた後の ESP。
    pub esp: u32,
}

/// 形の切り替わりの一段。
#[derive(Debug, Save)]
pub enum Level {
    /// 16 ビットから 32 ビットの関数を呼んでいる。
    Flat {
        /// 値の受け取り方。
        back: AfterFlat,
        /// 受け取るときに要る、16 ビットの引数。
        keep: Vec<u32>,
        /// 32 ビットのスタックに置いた写しの番地。
        scratch: Vec<Va>,
        /// 呼ぶ前の ESP。
        esp: u32,
    },
    /// 32 ビットから 16 ビットの手続きを呼んでいる。
    Procedure {
        /// 値の返し方。
        answer: Settle,
        /// 返すときに要る、32 ビットの引数。
        keep: Vec<u32>,
        /// 16 ビットのスタックに置いた写しの番地。
        scratch: Vec<Va>,
        /// 呼び出し元の枠。
        frame: Caller,
        /// 呼ぶ前の CPU の状態。
        cpu: Box<SegCpu>,
        /// 手続きの形。
        kind: ProcedureKind,
    },
    /// タスクは終わるか、例外を配っている。
    Leaving,
}

/// API の入口の一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Entry {
    /// 実装している関数。
    Api(Row),
    /// 実装していない関数。呼ばれたら、名前を挙げて止める。
    Missing {
        /// モジュール。
        module: String,
        /// 名前か序数。
        symbol: String,
    },
    /// 32 ビットの側の手続き。16 ビットの側が SetWindowLong などで受け取った番地。
    Procedure32(u32),
}

/// 32 ビットの側から呼べる 16 ビットの手続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Procedure {
    /// 手続きの形。
    pub kind: ProcedureKind,
    /// far の番地。
    pub far: u32,
}

/// 手続きの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum ProcedureKind {
    /// ウィンドウの手続き。
    Window,
    /// ダイアログの手続き (答えは AX の BOOL)。
    Dialog,
}
