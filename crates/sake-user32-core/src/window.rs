//! 一つのウィンドウの基本の記録。作るのも替えるのも [`crate::windows::Windows`] の表で、役割やメニューのように持つウィンドウの
//! 少ないものは、ハンドルをキーにした別の表に置く。

use kome::ThreadId;
use sake_geom::Rect;
use sake_save::Save;
use sake_text::Wide;
use sake_winapi::args::Hwnd;

/// デスクトップのウィンドウのハンドル (CI の Windows 実機の値)。ウィンドウの表には無い。
pub const DESKTOP: u32 = 0x0001_000C;

/// GetShellWindow の返すシェルのウィンドウ (クラス `Progman`) のハンドル。ウィンドウの表には無く、ゲストのウィンドウに渡すハンドルより小さい。
pub const SHELL: u32 = 0x0001_0000;

/// ウィンドウの家族の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Family {
    /// 親の無いウィンドウ (持ち主も無い)。
    Top,
    /// 親の無い、持ち主のあるウィンドウ (WS_CHILD の無い様式で hWndParent を渡したもの)。
    Owned {
        /// 持ち主 (子でないウィンドウ)。
        owner: Hwnd,
    },
    /// 子のウィンドウ (WS_CHILD)。
    Child {
        /// 親。
        parent: Hwnd,
        /// 子の番号 (GWL_ID)。
        id: u32,
    },
}

/// ウィンドウの寿命の段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Life {
    /// CreateWindowExA の途中で、WM_NCCREATE が戻った後。
    Creating,
    /// 作り終えた。
    Alive,
    /// DestroyWindow が隠し終え、WM_DESTROY を送っている (その子孫は、外すまで [`Life::Alive`] のまま)。
    Destroying,
    /// 木から外し、WM_NCDESTROY を待っている。
    Freeing,
    /// CreateWindowExA の途中で、WM_NCCREATE が戻る前。重なるウィンドウのクライアントはまだ決まっていない。
    Unborn,
}

/// クライアントの場所と、見えるか。表の外からは替えられない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Seat {
    /// 画面の座標のクライアントの長方形。
    pub(crate) client: Rect<i32>,
    /// 見えるか (WS_VISIBLE)。
    pub(crate) visible: bool,
}

/// これから表に入れるウィンドウ。欄は [`Window`] と同じで、`client` と `visible` も持つ。
#[derive(Debug)]
pub struct NewWindow {
    /// クラスのアトム。
    pub atom: u16,
    /// 作ったスレッド (メッセージの列の持ち主)。
    pub thread: ThreadId,
    /// ウィンドウの手続き。
    pub proc_addr: u32,
    /// WS_* の様式。
    pub style: u32,
    /// WS_EX_* の様式。
    pub ex_style: u32,
    /// 作成に渡したモジュール。
    pub instance: u32,
    /// 画面の座標のウィンドウの長方形。
    pub window: Rect<i32>,
    /// 題名。Windows と同じに UTF-16 で持ち、A 版の関数と手続きは既定の ANSI コードページで変える。
    pub text: Wide,
    /// 寿命の段階。
    pub life: Life,
    /// 家族の中の位置 (親と子の番号)。
    pub family: Family,
    /// 子 (Z 順の上から。GetWindow の GW_CHILD・GW_HWNDNEXT の順)。
    pub children: Vec<Hwnd>,
    /// 画面の座標のクライアントの長方形。
    pub client: Rect<i32>,
    /// 見えるか (WS_VISIBLE)。
    pub visible: bool,
}

/// 表にある一つのウィンドウ (Clone を実装しない。読むときは借りる)。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Window {
    /// クラスのアトム。
    pub atom: u16,
    /// 作ったスレッド (メッセージの列の持ち主)。
    pub thread: ThreadId,
    /// ウィンドウの手続き。
    pub proc_addr: u32,
    /// WS_* の様式。
    pub style: u32,
    /// WS_EX_* の様式。
    pub ex_style: u32,
    /// 作成に渡したモジュール。
    pub instance: u32,
    /// 画面の座標のウィンドウの長方形。
    pub window: Rect<i32>,
    /// クライアントの場所と、見えるか。
    pub(crate) seat: Seat,
    /// 題名。Windows と同じに UTF-16 で持ち、A 版の関数と手続きは既定の ANSI コードページで変える。
    pub text: Wide,
    /// 寿命の段階。
    pub life: Life,
    /// 家族の中の位置 (親と子の番号)。
    pub family: Family,
    /// 子 (Z 順の上から。GetWindow の GW_CHILD・GW_HWNDNEXT の順)。
    pub children: Vec<Hwnd>,
    /// SetParent で子になる前の持ち主。GW_OWNER は子になった後もこれを答える (guest/restylechild.golden の reparented)。
    pub kept_owner: Option<Hwnd>,
}

// どのウィンドウもこの大きさを持ち、ウィンドウの表の節は十一個分をまとめて取るので、欄を足して大きくすると、ウィンドウを作る全ての実行の
// 確保が増える (bench の alloc_bytes)。足す欄は詰め物に収めるか、持つウィンドウが少なければハンドルをキーにした表に置く。
#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<Window>() <= 344, "Window が大きくなった (ウィンドウを作る実行の確保が増える)");

impl Window {
    /// 画面の座標のクライアントの長方形。
    #[must_use]
    pub const fn client(&self) -> Rect<i32> {
        self.seat.client
    }

    /// 自分は見えるか (WS_VISIBLE)。親は見ない。
    #[must_use]
    pub const fn visible(&self) -> bool {
        self.seat.visible
    }

    /// 最小化してあるか (WS_MINIMIZE)。
    ///
    /// # 契約
    /// - 後: 様式に WS_MINIMIZE があれば `true` @test(sake::guests d2dfail::the_default_host_matches_windows)
    #[must_use]
    pub const fn minimized(&self) -> bool {
        self.style & crate::styles::WS_MINIMIZE != 0
    }
}

impl From<NewWindow> for Window {
    fn from(new: NewWindow) -> Self {
        let NewWindow { atom, thread, proc_addr, style, ex_style, instance, window, text, life, family, children, client, visible } = new;
        Self { atom, thread, proc_addr, style, ex_style, instance, window, seat: Seat { client, visible }, text, life, family, children, kept_owner: None }
    }
}
