//! WM_NCHITTEST の答え (当たり) と、それで決まるマウスのメッセージ。
//!
//! 当たりがクライアントならマウスのメッセージはそのまま (lParam はクライアントの座標)。クライアントの外
//! (HTCAPTION・HTBORDER ほか) なら、同じボタンのクライアントの外のメッセージ (WM_NCMOUSEMOVE・
//! WM_NCLBUTTONDOWN …、番号は WM_MOUSEMOVE … から 0x160 引いた数) になり、wParam は当たり、lParam は画面の
//! 座標。クライアントの外の二度押しはクラスの CS_DBLCLKS によらない。HTNOWHERE と HTERROR は WM_SETCURSOR の
//! 後でマウスのメッセージを捨てる (ホイールは配る)。HTTRANSPARENT は WM_SETCURSOR を送らず、ホイールも
//! 含めて捨てる (下に同じスレッドのウィンドウが無いとき)。Windows 実機: guest/nchit.golden。

use super::Message;
use super::input::point_lparam;

/// HTCLIENT。
pub const HTCLIENT: u32 = 1;
/// HTTRANSPARENT (-1)。
pub const HTTRANSPARENT: u32 = 0xFFFF_FFFF;
/// HTNOWHERE。
const HTNOWHERE: u32 = 0;
/// HTERROR (-2)。
const HTERROR: u32 = 0xFFFF_FFFE;
/// WM_MOUSEMOVE。
const WM_MOUSEMOVE: u32 = 0x0200;
/// WM_MOUSEWHEEL。
const WM_MOUSEWHEEL: u32 = 0x020A;
/// WM_XBUTTONDBLCLK (クライアントの外の番号を持つマウスのメッセージの最後)。
const WM_XBUTTONDBLCLK: u32 = 0x020D;
/// クライアントのマウスのメッセージの番号から、クライアントの外の番号へ引く数 (WM_MOUSEMOVE 0x200 → WM_NCMOUSEMOVE 0xA0)。
const NONCLIENT_OFFSET: u32 = 0x160;

/// 当たりで決まる、入力のメッセージの行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// 取り出して配る。
    Deliver,
    /// 列から外して捨て、次を選ぶ。
    Discard,
}

/// WM_NCHITTEST の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// クライアント (HTCLIENT)。
    Client,
    /// 下のウィンドウへ通す (HTTRANSPARENT)。
    Transparent,
    /// クライアントの外。値は当たりの番号 (HTCAPTION など。HTNOWHERE・HTERROR も含む)。
    Outside(u32),
}

impl Hit {
    /// 手続きの戻り値を当たりにする。
    ///
    /// # 契約
    /// - 後: HTCLIENT は `Client`、HTTRANSPARENT は `Transparent`、他は `Outside` @test(sake::guests nchit::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 戻り値はどの値でも (手続きが返した値を分けるだけ)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Hit)]
    pub const fn of(result: u32) -> Hit {
        match result {
            HTCLIENT => Hit::Client,
            HTTRANSPARENT => Hit::Transparent,
            code => Hit::Outside(code),
        }
    }

    /// 当たりの番号 (WM_SETCURSOR の lParam の下位と、クライアントの外のメッセージの wParam)。
    ///
    /// # 契約
    /// - 後: `of` の逆 @test(sake::guests nchit::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (手続きが返した値を写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(Hit) -> u32)]
    pub const fn code(self) -> u32 {
        match self {
            Hit::Client => HTCLIENT,
            Hit::Transparent => HTTRANSPARENT,
            Hit::Outside(code) => code,
        }
    }

    /// 入力のメッセージを配るか捨てるか (`wheel` はホイールのメッセージか)。
    ///
    /// # 契約
    /// - 後: HTTRANSPARENT は捨てる。HTNOWHERE と HTERROR はホイールでなければ捨てる。他は配る @test(sake::guests nchit::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Hit, bool) -> Fate)]
    pub const fn fate(self, wheel: bool) -> Fate {
        match self {
            Hit::Transparent => Fate::Discard,
            Hit::Outside(HTNOWHERE | HTERROR) if !wheel => Fate::Discard,
            Hit::Client | Hit::Outside(_) => Fate::Deliver,
        }
    }

    /// 取り除くマウスの入力に WM_SETCURSOR を送るか。
    ///
    /// # 契約
    /// - 後: HTTRANSPARENT でなければ真 @test(sake::guests nchit::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Hit) -> bool)]
    pub const fn sets_cursor(self) -> bool {
        !matches!(self, Hit::Transparent)
    }

    /// 当たりで決まる、取り出すメッセージ。
    ///
    /// # 契約
    /// - 後: クライアントか、ホイールか、マウスでないメッセージならそのまま。クライアントの外のマウスのメッセージなら、番号を 0x160 引き、wParam を当たり、lParam を画面の座標にする @test(sake::guests nchit::the_default_host_matches_windows)
    #[must_use]
    pub fn message(self, message: Message) -> Message {
        let mouse = WM_MOUSEMOVE <= message.message && message.message <= WM_XBUTTONDBLCLK && message.message != WM_MOUSEWHEEL;
        match self {
            Hit::Outside(code) if mouse => Message { message: message.message.wrapping_sub(NONCLIENT_OFFSET), wparam: code, lparam: point_lparam(message.pt), ..message },
            Hit::Client | Hit::Transparent | Hit::Outside(_) => message,
        }
    }
}

#[cfg(kani)]
mod proofs;
