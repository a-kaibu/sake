//! `SHBrowseForFolderA` と `W` の入口: テンプレートを書き、手続きの番地を得て、箱を開いて閉じるのを待つ。

use std::marker::PhantomData;

use sake_save::Save;
use sake_winapi::encoding::Form;
use sake_winapi::portable::BrowseInfoAt;
use sake_winapi::step::{Operation, Step};

use super::{BrowseCase, Boxes, Export, Next, Request, Told, Turn, allocate, call, done, info_at, path, refused, value};
use crate::browse::template::template;

/// テンプレートの前の、呼び出しの欄 (BROWSEINFO の番地と文字種) の長さ。
const COOKIE: u32 = 8;

/// 入口の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 欄とテンプレートのブロックを取った。
    Copied { owner: u32 },
    /// 手続きの番地が分かった。
    Procedured { owner: u32, block: u32 },
    /// 箱が閉じた。
    Closed { block: u32 },
    /// ブロックを返して最後のエラーを消した。
    Cleared { list: u32 },
}

/// SHBrowseForFolderA と SHBrowseForFolderW (`F` は関数の文字種)。
pub struct Browse<F>(PhantomData<F>);

impl<F: Form> Operation for Browse<F> {
    type Args = (BrowseInfoAt,);
    type State<'a> = Boxes<'a>;
    type Ask = Request;
    type Next = Next;

    fn start(mut state: Boxes<'_>, (argument,): (BrowseInfoAt,)) -> Turn {
        let address = argument.at();
        let (info, box_) = info_at(&mut state.guest, address.get(), state.word)?;
        if info.root == 0 {
            return Err(refused(BrowseCase::DesktopRoot));
        }
        if path::parts_in(&mut state.guest, info.root)?.is_empty() {
            return Err(refused(BrowseCase::DriveRoot));
        }
        let title = path::text_at(&mut state.guest, info.title, F::ENCODING)?;
        let mut bytes = Vec::from(address.get().to_le_bytes());
        bytes.extend_from_slice(&F::ENCODING.unicode().to_le_bytes());
        bytes.extend_from_slice(&template(box_, &title));
        allocate(Vec::new(), bytes, Stage::Copied { owner: info.owner })
    }

    fn resume(state: Boxes<'_>, next: Next, reply: Told) -> Turn {
        let mut state = state;
        super::resumed(&mut state, next, reply)
    }
}

/// 呼んだ関数が戻った後の `stage` を続ける。
pub(super) fn resumed(_state: &mut Boxes<'_>, stage: Stage, reply: &Told) -> Turn {
    match stage {
        Stage::Copied { owner } => Ok(Step::Ask(Request::Procedure, Stage::Procedured { owner, block: value(reply)? }.into())),
        Stage::Procedured { owner, block } => {
            let args = vec![0, block.wrapping_add(COOKIE), owner, value(reply)?, block];
            call(Export::DialogBox, args, Stage::Closed { block })
        }
        Stage::Closed { block } => {
            let list = value(reply)?;
            Ok(Step::Ask(Request::Finish(vec![(block, "フォルダーの箱のテンプレート")]), Stage::Cleared { list }.into()))
        }
        Stage::Cleared { list } => done(list),
    }
}

