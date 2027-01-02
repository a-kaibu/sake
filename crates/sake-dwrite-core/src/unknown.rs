//! どのオブジェクトも持つ IUnknown の方法。面と参照の数は [`Own`] で殻に頼む。

pub mod ids;
#[cfg(test)]
mod tests;

use crate::analysis::numbers::rules::Digits;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::DwriteCase;
use crate::layout::grips::Grip;
use ids::{Class, Face, face_of};

/// S_OK。
const S_OK: u32 = 0;

/// オブジェクトの表。
pub trait Table {
    /// ポインタ `this` のオブジェクトの種類。
    fn class(&self, this: ComObject) -> Option<Class>;
    /// ポインタ `this` の数字の置き換えの置き換え方。数字の置き換えでなければ `None`。
    fn digits(&self, this: ComObject) -> Option<Digits>;
    /// 最後の参照を放すときに、オブジェクト `this` が持っている参照。
    fn grips(&self, this: ComObject) -> Vec<Grip>;
}

/// 方法が借りるもの。
pub struct Owners<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// 殻への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    /// 参照を一つ足す。増やした後の数が返る。
    AddRef(ComObject),
    /// オブジェクトの面のポインタに参照を一つ足して返す。
    Face(ComObject, Face),
    /// 参照を一つ減らす (最後なら持っていたものも放す)。残りの数が返る。
    Drop(ComObject),
    /// ゲストのオブジェクトの Release を呼ぶ。
    Release(u32),
}

impl Ask for Own {
    /// 参照の数かポインタ。
    type Reply = u32;
}

/// 頼みが済んだ後。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Owned {
    /// 返った数を答える。
    Counted,
    /// ポインタを `out` へ書いて S_OK。
    Written(WordOut),
    /// 残りが無ければ、ゲストのオブジェクトを放す。
    Dropped(Vec<u32>),
    /// 残りのゲストのオブジェクト (後ろから放す)。
    Releasing(Vec<u32>),
}

fn class(owners: &Owners<'_>, this: ComObject) -> Result<Class, Halt> {
    owners.table.class(this).ok_or(Halt::Refused(DwriteCase::NotObject.into()))
}

/// IUnknown::QueryInterface の引数。
type Query = (ComObject, Va, WordOut);

/// # 契約
/// - 後: まず出力先を NULL にし (レイアウトだけは初めに書かない)、答える面があればそのポインタを頼む。無ければ NULL を書いて失敗の HRESULT @test(tests::a_query_asks_for_the_face) @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests dwformat::the_default_host_matches_windows)
fn queried(mut owners: Owners<'_>, (this, iid, out): Query) -> Result<Step<Own, Owned>, Halt> {
    let class = class(&owners, this)?;
    if class != Class::Layout {
        owners.guest.write(out.at(), &out.encoded(0))?;
    }
    let wanted: [u8; 16] = owners.guest.read(iid)?;
    match face_of(class, wanted) {
        Ok(face) => Ok(Step::Ask(Own::Face(this, face), Owned::Written(out))),
        Err(refused) => {
            owners.guest.write(out.at(), &out.encoded(0))?;
            Ok(Step::Done(Answer::new(refused)))
        }
    }
}

/// 次のゲストのオブジェクトの Release を頼む。無ければ 0。
fn releasing(mut guests: Vec<u32>) -> Step<Own, Owned> {
    match guests.pop() {
        Some(object) => Step::Ask(Own::Release(object), Owned::Releasing(guests)),
        None => Step::Done(Answer::new(0)),
    }
}

/// # 契約
/// - 後: 参照を一つ減らすことを頼む。最後だったら、持っていたゲストのオブジェクトを並びの順に放して 0 @test(tests::the_last_release_releases_the_guests) @test(sake::guests dwlayheld::the_default_host_matches_windows)
fn released(owners: Owners<'_>, this: ComObject) -> Result<Step<Own, Owned>, Halt> {
    class(&owners, this)?;
    let mut guests: Vec<u32> = owners
        .table
        .grips(this)
        .into_iter()
        .filter_map(|grip| match grip {
            Grip::Collection(_) => None,
            Grip::Guest(object) => Some(object),
        })
        .collect();
    guests.reverse();
    Ok(Step::Ask(Own::Drop(this), Owned::Dropped(guests)))
}

/// 頼みが済んだ後の続き。
fn resumed(mut owners: Owners<'_>, owned: Owned, reply: u32) -> Result<Step<Own, Owned>, Halt> {
    Ok(match owned {
        Owned::Written(out) => {
            owners.guest.write(out.at(), &out.encoded(reply))?;
            Step::Done(Answer::new(S_OK))
        }
        Owned::Dropped(guests) if reply == 0 => releasing(guests),
        Owned::Counted | Owned::Dropped(_) => Step::Done(Answer::new(reply)),
        Owned::Releasing(guests) => releasing(guests),
    })
}

/// `Operation` の形の方法を一つ。
macro_rules! operation {
    ($(#[$doc:meta])* $name:ident($args:ty) = |$owners:ident, $given:pat_param| $start:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Owners<'a>;
            type Ask = Own;
            type Next = Owned;

            fn start($owners: Owners<'_>, $given: $args) -> Result<Step<Own, Owned>, Halt> {
                $start
            }

            fn resume(owners: Owners<'_>, owned: Owned, reply: u32) -> Result<Step<Own, Owned>, Halt> {
                resumed(owners, owned, reply)
            }
        }
    };
}

operation! {
    /// IUnknown::QueryInterface。
    ///
    /// 後: まず出力先を NULL にする (書けなければ参照は増えない。レイアウトだけは初めに書かず、書けなくても参照が増える)。自分の
    /// インターフェイスのどの版も同じポインタ、工場と形式の IUnknown は別の一つのポインタを書き、参照を一つ増やして S_OK。他は
    /// E_NOINTERFACE (書体の実体は E_NOTIMPL)。最後のエラーは変えない。
    QueryInterface(Query) = |owners, args| queried(owners, args)
}

operation! {
    /// IUnknown::AddRef。
    ///
    /// 後: 参照を一つ増やし、増やした後の数。
    AddRef((ComObject,)) = |_owners, (this,)| Ok(Step::Ask(Own::AddRef(this), Owned::Counted))
}

operation! {
    /// IUnknown::Release。
    ///
    /// 後: 参照を一つ減らし、減らした後の数。0 なら全てのポインタを空け、持っていたものも放す (レイアウトと形式の持つゲストの
    /// オブジェクトは Release を呼ぶ)。
    Release((ComObject,)) = |owners, (this,)| released(owners, this)
}
