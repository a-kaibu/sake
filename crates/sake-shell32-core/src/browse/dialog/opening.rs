//! WM_INITDIALOG: 木を作り、書体と画像の一覧を付け、根を入れて開き、選んで、呼び返しに知らせる。

use sake_save::Save;
use sake_winapi::encoding::Encoding;
use sake_winapi::step::Step;

use super::{Boxes, Export, Next, Node, Open, Request, Told, Turn, allocate, call, call_after, choosing, filling, info_at, open_at, open_mut, path, value, words};
use crate::browse::controls;
use crate::browse::template::{STATUS_ID, TREE_ID};

/// 木のウィンドウクラスの名前と、それを登録する DLL の名前。
const NAMES: &[u8] = b"SysTreeView32\0comctl32.dll\0";
/// [`NAMES`] の中の DLL の名前の位置。
const LIBRARY_AT: u32 = 14;
/// WS_EX_NOPARENTNOTIFY と WS_EX_CLIENTEDGE。
const TREE_EX_STYLE: u32 = 0x204;
/// 木の様式 (guest/shbrowse.golden)。
const TREE_STYLE: u32 = 0x5001_4001;
/// SWP_NOSIZE・SWP_NOMOVE・SWP_NOACTIVATE。
const KEEP_PLACE: u32 = 0x0013;
const WM_SETFONT: u32 = 0x0030;
const WM_GETFONT: u32 = 0x0031;
const TVM_SETIMAGELIST: u32 = 0x1109;
const TVM_SETITEMHEIGHT: u32 = 0x111B;
/// 箱の木の項目の高さ (guest/shbrowse.golden)。
const ROW: u32 = 18;
const TVM_EXPAND: u32 = 0x1102;
const TVM_SELECTITEM: u32 = 0x110B;
const TVE_EXPAND: u32 = 2;
const TVGN_CARET: u32 = 9;
/// 呼び返しの BFFM_INITIALIZED。
const INITIALIZED: u32 = 1;
/// 画像の一辺。
const SIDE: u32 = 16;

/// WM_INITDIALOG の段。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 名前のブロックを取った。
    Named { hwnd: u32 },
    /// comctl32 を読み込んだ。
    Loaded { hwnd: u32, class: u32 },
    /// 木を作った。
    Created { hwnd: u32, class: u32 },
    /// 状態の Static を引いた。
    Status { hwnd: u32 },
    /// 木を並びに置いた。
    Placed { hwnd: u32 },
    /// ダイアログの書体を引いた。
    Fonted { hwnd: u32 },
    /// 木に書体を付けた。
    FontSet { hwnd: u32 },
    /// システムの画像の一覧が出来た。
    Pictured { hwnd: u32 },
    /// 一覧を付けた。
    Imaged { hwnd: u32 },
    /// 項目の高さを決めた。
    Sized { hwnd: u32 },
    /// 根のフォルダーの中身を引いた。
    Listed { hwnd: u32 },
    /// 根を開いた。
    Expanded { hwnd: u32 },
    /// 根を選んだ。
    Selected { hwnd: u32 },
    /// BFFM_INITIALIZED が戻った。
    Initialized { hwnd: u32 },
}

/// 箱 `hwnd` の WM_INITDIALOG。`cookie` は呼び出しの欄のブロック。
pub(super) fn start(state: &mut Boxes<'_>, hwnd: u32, cookie: u32) -> Turn {
    let [address, unicode] = words::<2>(&mut state.guest, cookie)?;
    let (info, _) = info_at(&mut state.guest, address, state.word)?;
    let parts = path::parts_in(&mut state.guest, info.root)?;
    let root = Node { parts, handle: 0, filled: false };
    let open = Open { info: address, encoding: if unicode == 0 { Encoding::Ansi } else { Encoding::Wide }, tree: 0, nodes: vec![root], selected: 0, quiet: true, changed: false };
    state.open.insert(hwnd, open);
    allocate(Vec::new(), NAMES.to_vec(), Stage::Named { hwnd })
}

fn send(to: u32, message: u32, wparam: u32, lparam: u32, next: Stage) -> Turn {
    call(Export::Send, vec![to, message, wparam, lparam], next)
}

/// 呼んだ関数が戻った後の `stage` を続ける。
pub(super) fn resumed(state: &mut Boxes<'_>, stage: Stage, reply: Told) -> Turn {
    match stage {
        Stage::Named { hwnd } => {
            let class = value(&reply)?;
            call(Export::LoadLibrary, vec![class.wrapping_add(LIBRARY_AT)], Stage::Loaded { hwnd, class })
        }
        Stage::Loaded { hwnd, class } => created(state, hwnd, class),
        Stage::Created { hwnd, class } => {
            let tree = value(&reply)?;
            open_mut(state.open, hwnd)?.tree = tree;
            let args = vec![hwnd, u32::from(STATUS_ID)];
            call_after(vec![(class, "木のクラスの名前")], Export::Item, args, Stage::Status { hwnd })
        }
        Stage::Status { hwnd } => {
            let tree = open_at(state.open, hwnd)?.tree;
            let args = vec![tree, value(&reply)?, 0, 0, 0, 0, KEEP_PLACE];
            call(Export::Position, args, Stage::Placed { hwnd })
        }
        Stage::Placed { hwnd } => send(hwnd, WM_GETFONT, 0, 0, Stage::Fonted { hwnd }),
        Stage::Fonted { hwnd } => {
            let tree = open_at(state.open, hwnd)?.tree;
            send(tree, WM_SETFONT, value(&reply)?, 0, Stage::FontSet { hwnd })
        }
        Stage::FontSet { hwnd } => call(Export::ImageList, vec![SIDE], Stage::Pictured { hwnd }),
        Stage::Pictured { hwnd } => {
            let tree = open_at(state.open, hwnd)?.tree;
            send(tree, TVM_SETIMAGELIST, 0, value(&reply)?, Stage::Imaged { hwnd })
        }
        Stage::Imaged { hwnd } => {
            let tree = open_at(state.open, hwnd)?.tree;
            send(tree, TVM_SETITEMHEIGHT, ROW, 0, Stage::Sized { hwnd })
        }
        Stage::Sized { hwnd } => {
            let parts = open_at(state.open, hwnd)?.nodes.first().ok_or_else(super::mismatched)?.parts.clone();
            Ok(Step::Ask(Request::List(parts), Next::from(Stage::Listed { hwnd })))
        }
        Stage::Listed { hwnd } => {
            let Told::Entries(entries) = reply else { return Err(super::mismatched()) };
            filling::root(state, hwnd, &entries)
        }
        Stage::Expanded { hwnd } => {
            let open = open_at(state.open, hwnd)?;
            let root = open.nodes.first().ok_or_else(super::mismatched)?.handle;
            send(open.tree, TVM_SELECTITEM, TVGN_CARET, root, Stage::Selected { hwnd })
        }
        Stage::Selected { hwnd } => {
            let open = open_mut(state.open, hwnd)?;
            open.quiet = false;
            open.changed = false;
            let (info, _) = info_at(&mut state.guest, open.info, state.word)?;
            if info.callback == 0 {
                return focus(state, hwnd);
            }
            let args = [u64::from(hwnd), u64::from(INITIALIZED), 0, info.param];
            Ok(Step::Ask(Request::Callback { target: info.callback, args }, Next::from(Stage::Initialized { hwnd })))
        }
        Stage::Initialized { hwnd } => {
            if open_at(state.open, hwnd)?.changed {
                focus(state, hwnd)
            } else {
                choosing::announce(state, hwnd, choosing::Then::Focus)
            }
        }
    }
}

fn created(state: &mut Boxes<'_>, hwnd: u32, class: u32) -> Turn {
    let (_, box_) = info_at(&mut state.guest, open_at(state.open, hwnd)?.info, state.word)?;
    let area = controls(box_).tree;
    let args = vec![
        TREE_EX_STYLE, class, 0, TREE_STYLE, area.x.cast_unsigned(), area.y.cast_unsigned(),
        area.width.cast_unsigned(), area.height.cast_unsigned(), hwnd, u32::from(TREE_ID), 0, 0,
    ];
    call(Export::CreateWindow, args, Stage::Created { hwnd, class })
}

/// 根の子を入れた後、根を開く。
pub(super) fn expand_root(state: &Boxes<'_>, hwnd: u32) -> Turn {
    let open = open_at(state.open, hwnd)?;
    let root = open.nodes.first().ok_or_else(super::mismatched)?.handle;
    send(open.tree, TVM_EXPAND, TVE_EXPAND, root, Stage::Expanded { hwnd })
}

/// 箱の焦点を木に移して WM_INITDIALOG に 0 を答える。
pub(super) fn focus(state: &Boxes<'_>, hwnd: u32) -> Turn {
    let tree = open_at(state.open, hwnd)?.tree;
    call(Export::Focus, vec![tree], super::choosing::Stage::Focused)
}

