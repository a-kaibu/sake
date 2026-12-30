//! `SHGetFileInfoW` の処理。絵を決め、comctl32 に一覧を頼み、済んだら SHFILEINFOW を書く。

use sake_save::Save;
use sake_winapi::args::{DataLength, FileAttributes, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::FileInfoAt;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{After, Subject, art_of_items, art_of_name, error_after, request, writes};
use crate::change::Namespace;
use crate::itemlist::{item_at, kind_in};

/// 幅 `word` の SHFILEINFOW の大きさ。
const fn info_size(word: Word) -> u32 {
    match word {
        Word::Narrow => 692,
        Word::Wide => 696,
    }
}
/// 名前の長さの上限 (MAX_PATH)。
const MAX_PATH: u32 = 260;
/// ITEMIDLIST の項目の数の上限 (sake の作るものはこれより少ない)。
const MOST_ITEMS: u32 = 64;

sake_core::cases! {
    /// SHGetFileInfoW の、扱わない使い方。
    FileInfoCase {
        Unmeasured = "一覧の番号を問わない旗、SHFILEINFOW より小さい大きさ、名前を見ない呼び出しの空でない名前、項目の無い ITEMIDLIST の SHGetFileInfoW (Windows で測っていない)",
        UnreadableName = "読めないか 260 単位以上の SHGetFileInfoW の名前",
        ForeignItems = "読めないか sake が作っていない ITEMIDLIST の SHGetFileInfoW",
    }
}

/// comctl32 に頼む、一辺 `side` のシステムの一覧。答えはハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MakeList {
    /// 絵の一辺の画素の数。
    pub side: u32,
}

impl Ask for MakeList {
    type Reply = u32;
}

/// 一覧が出来た後に書く答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Answering {
    /// SHFILEINFOW の番地。
    info: FileInfoAt,
    /// 一覧の中の番号。
    index: u32,
    /// 答えた後に書く最後のエラー。
    error: Option<WinError>,
}

/// 借りる状態。
pub struct View<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 文書のフォルダーの番号を問うたことがあるか。
    pub documents: &'a mut bool,
    /// シェルが名前を扱ったかの記録 (SHGetFileInfoW は扱う、guest/shchange3.golden)。
    pub namespace: &'a mut Namespace,
}

/// 呼び出し。
#[derive(Debug)]
pub struct GetFileInfoW;

/// 番地 `at` の、終わりの 0 を含めない UTF-16 の名前。
fn name_at(guest: &mut Guest<'_>, at: Va) -> Result<Vec<u16>, Halt> {
    let mut name = Vec::new();
    for unit in 0..MAX_PATH {
        let at = at.wrapping_add(unit.wrapping_mul(2));
        match u16::from_le_bytes(guest.read(at).map_err(|_| Halt::Refused(FileInfoCase::UnreadableName.into()))?) {
            0 => return Ok(name),
            unit => name.push(unit),
        }
    }
    Err(Halt::Refused(FileInfoCase::UnreadableName.into()))
}

/// 番地 `list` の ITEMIDLIST の項目の種類。
fn kinds_at(guest: &mut Guest<'_>, list: Va) -> Result<Vec<crate::itemlist::Kind>, Halt> {
    let foreign = || Halt::Refused(FileInfoCase::ForeignItems.into());
    let mut kinds = Vec::new();
    let mut at = list.get();
    for _ in 0..MOST_ITEMS {
        let size = u16::from_le_bytes(guest.read(Va::new(at)).map_err(|_| foreign())?);
        if size == 0 {
            return Ok(kinds);
        }
        let item = item_at(at, size);
        let head: [u8; 3] = guest.read(Va::new(item.body)).map_err(|_| foreign())?;
        kinds.push(kind_in(&head).ok_or_else(foreign)?);
        at = item.next;
    }
    Err(foreign())
}

impl Operation for GetFileInfoW {
    type Args = (Va, FileAttributes, FileInfoAt, DataLength, Flags);
    type State<'a> = View<'a>;
    type Ask = MakeList;
    type Next = Answering;

    fn start(mut view: View<'_>, (path, attributes, info, size, flags): Self::Args) -> Result<Step<MakeList, Answering>, Halt> {
        let unmeasured = || Halt::Refused(FileInfoCase::Unmeasured.into());
        let asked = request(flags.0).filter(|_| size.0 >= info_size(info.width())).ok_or_else(unmeasured)?;
        view.namespace.load();
        let art = match asked.subject {
            Subject::Items => art_of_items(&kinds_at(&mut view.guest, path)?).ok_or_else(unmeasured)?,
            Subject::Name => art_of_name(&name_at(&mut view.guest, path)?, attributes.0),
            Subject::List => {
                let name = name_at(&mut view.guest, path)?;
                if !name.is_empty() {
                    return Err(unmeasured());
                }
                art_of_name(&name, attributes.0)
            }
        };
        let error = error_after(asked.subject, art, view.documents).map(|after| match after {
            After::Success => WinError::SUCCESS,
            After::TooManyPosts => WinError::code::<0x12A>(),
        });
        Ok(Step::Ask(MakeList { side: asked.side }, Answering { info, index: art.number(), error }))
    }

    fn resume(mut view: View<'_>, Answering { info, index, error }: Answering, list: u32) -> Result<Step<MakeList, Answering>, Halt> {
        for (address, bytes) in writes(info.at(), index, info.width()) {
            view.guest.write(address, &bytes)?;
        }
        Ok(Step::Done(Answer { value: list, error, upper: None, single: false }))
    }
}
