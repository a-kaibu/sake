//! IsDialogMessage のキーの扱いと、並びを巡る計算。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};

/// WS_GROUP。
const WS_GROUP: u32 = 0x0002_0000;
/// WS_TABSTOP。
pub const WS_TABSTOP: u32 = 0x0001_0000;
/// DLGC_WANTARROWS。
const DLGC_WANTARROWS: u32 = 0x0001;
/// DLGC_WANTTAB。
const DLGC_WANTTAB: u32 = 0x0002;
/// DLGC_WANTALLKEYS (WM_GETDLGCODE に MSG を渡したときは DLGC_WANTMESSAGE)。
const DLGC_WANTALLKEYS: u32 = 0x0004;

/// 並びを進む向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// 次へ。
    Next,
    /// 前へ。
    Previous,
}

/// IsDialogMessageA が自分で扱うキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Enter。
    Enter,
    /// Esc。
    Escape,
    /// Tab (向きは Shift で決まる)。
    Tab,
    /// 矢印。
    Arrow(Way),
    /// 他のキー。
    Other,
}

/// 仮想キー `vk` の、IsDialogMessageA の扱い。
///
/// # 契約
/// - 後: 9 は Tab、0x0D は Enter、0x1B は Esc、0x25 (左) と 0x26 (上) は前への矢印、0x27 (右) と 0x28 (下) は次への矢印、他は [`Key::Other`] @kani(user_dialog_keys)
#[must_use]
pub const fn key(vk: u32) -> Key {
    match vk {
        0x09 => Key::Tab,
        0x0D => Key::Enter,
        0x1B => Key::Escape,
        0x25 | 0x26 => Key::Arrow(Way::Previous),
        0x27 | 0x28 => Key::Arrow(Way::Next),
        _ => Key::Other,
    }
}

/// 符号 `code` のコントロールが、キー `key` を自分で受けるか (受けるなら、扱わずに配る)。
///
/// # 契約
/// - 後: DLGC_WANTALLKEYS なら真。Tab は DLGC_WANTTAB、矢印は DLGC_WANTARROWS でも真 @kani(user_dialog_keys)
#[must_use]
pub const fn wanted(code: u32, key: Key) -> bool {
    let own = match key {
        Key::Tab => DLGC_WANTTAB,
        Key::Arrow(_) => DLGC_WANTARROWS,
        Key::Enter | Key::Escape | Key::Other => 0,
    };
    code & (DLGC_WANTALLKEYS | own) != 0
}

/// 並びの一つの、行き先を探すのに見るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stop {
    /// 様式。
    pub style: u32,
    /// 見えて使えるか。
    pub open: bool,
}

/// `at` から `way` へ一つ進んだ位置 (`len` 個の並びを巡る)。
///
/// # 契約
/// - 拒む: 空の並びなら 0
/// - 後: 次か前の位置。端は反対の端へ巡る @kani(user_dialog_walks)
#[must_use]
fn step(at: usize, len: usize, way: Way) -> usize {
    match way {
        Way::Next => {
            let next = at.saturating_add(1);
            if next < len { next } else { 0 }
        }
        Way::Previous => at.checked_sub(1).absent(Absent::PastEnd, len.saturating_sub(1)),
    }
}

/// 並び `stops` の `at` から `way` へ進んで、初めの見えて使える WS_TABSTOP の位置。
///
/// # 契約
/// - 拒む: 他に無ければ `at`
/// - 後: 一周する間の初めの見えて使える WS_TABSTOP の位置 @kani(user_dialog_walks) @test(sake::guests dlgspy::the_default_host_matches_windows)
#[must_use]
pub fn next_tab(stops: &[Stop], at: usize, way: Way) -> usize {
    let mut place = at;
    for _ in 0..stops.len() {
        place = step(place, stops.len(), way);
        if place != at && stops.get(place).is_some_and(|stop| stop.open && stop.style & WS_TABSTOP != 0) {
            return place;
        }
    }
    at
}

/// 並び `stops` の `at` から、組の中で `way` へ一つ進んだ位置。組は WS_GROUP の子から次の WS_GROUP の子の前までで、並びの端を
/// またぐ (Windows 実機 guest/dlgspy.golden の down.wrap・up.wrap: 並びの初めの WS_GROUP の無い子は、最後の組の終わり)。
///
/// # 契約
/// - 後: 進む先が組の中ならそこ。組を出るなら、次へは組の初めの WS_GROUP の子、前へは組の終わりの子。WS_GROUP が並びに無ければ巡るだけ @kani(user_dialog_walks) @test(sake::guests dlgspy::the_default_host_matches_windows)
#[must_use]
fn beside(stops: &[Stop], at: usize, way: Way) -> usize {
    let leads = |place: usize| stops.get(place).is_some_and(|stop| stop.style & WS_GROUP != 0);
    let near = step(at, stops.len(), way);
    // 組を出るのは、次へ進んで WS_GROUP の子に着くときと、WS_GROUP の子から前へ進むとき。
    let (leaves, back) = match way {
        Way::Next => (leads(near), Way::Previous),
        Way::Previous => (leads(at), Way::Next),
    };
    if !leaves {
        return near;
    }
    let mut place = at;
    for _ in 0..stops.len() {
        let beyond = step(place, stops.len(), back);
        let edge = match way {
            Way::Next => leads(place),
            Way::Previous => leads(beyond),
        };
        if edge {
            return place;
        }
        place = beyond;
    }
    place
}

/// 並び `stops` の `at` の組の中で、`way` へ進んで初めの見えて使えるものの位置。
///
/// # 契約
/// - 拒む: 組に他に無ければ `at`
/// - 後: 組を一周する間の初めの見えて使えるものの位置 @kani(user_dialog_walks) @test(sake::guests dlgspy::the_default_host_matches_windows)
#[must_use]
pub fn next_in_group(stops: &[Stop], at: usize, way: Way) -> usize {
    let mut place = at;
    for _ in 0..stops.len() {
        place = beside(stops, place, way);
        if place == at || stops.get(place).is_some_and(|stop| stop.open) {
            return place;
        }
    }
    at
}

/// IsDialogMessageA の、メッセージの番号ごとの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// 手続きへ配る。
    Dispatch,
    /// 押した左のボタン ([`super::navigate::clicked`])。
    Click,
    /// 押したキー ([`super::navigate::pressed`])。
    Key,
    /// 文字。
    Char,
    /// 測っていない入力。
    Unmeasured,
}

/// メッセージ `message` の扱い。
///
/// # 契約
/// - 後: 0x0201 は [`Route::Click`]、0x0100 は [`Route::Key`]、0x0102 は [`Route::Char`]、0x0101・0x0202・0x0203 とクライアントの外の左のボタンと動き (guest/dlgnc.golden) と入力でないものは [`Route::Dispatch`]、他のキー (0x0109 まで) とボタンとホイール (0x00A4 から 0x00AD、0x020E まで) は [`Route::Unmeasured`] @kani(user_dialog_message_input)
#[must_use]
pub const fn route(message: u32) -> Route {
    match message {
        0x0201 => Route::Click,
        0x0100 => Route::Key,
        0x0102 => Route::Char,
        0x0103..=0x0109 | 0x00A4..=0x00AD | 0x0204..=0x020E => Route::Unmeasured,
        _ => Route::Dispatch,
    }
}
