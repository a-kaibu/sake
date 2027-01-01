//! WMF の再生 (`PlayMetaFile`)。レコードの順に DC の状態を変えて描き、作ったオブジェクトの表を持つ。
//!
//! 再生の後は、始めに選んでいたペンとブラシを選び直し、作ったオブジェクトを消す (guest/playmeta.golden の pen と brush)。
//! 写像や色などの DC の値は、レコードが置いたまま残る。

use sake_winapi::step::Halt;

use self::records::{Command, Made, Program, Step};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;

pub mod onto;
pub mod records;
#[cfg(test)]
mod tests;

/// 選んでいるペンとブラシ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selected {
    /// ペン。
    pub pen: Hgdi,
    /// ブラシ。
    pub brush: Hgdi,
}

/// 再生の描き先。1 つの DC への操作。
pub trait Player {
    /// DC の状態を変えるか描く。
    ///
    /// # Errors
    ///
    /// 描けない状態。
    fn apply(&mut self, command: &Command) -> Result<(), Halt>;

    /// オブジェクトを作る。
    ///
    /// # Errors
    ///
    /// 作れない中身。
    fn create(&mut self, object: Made) -> Result<Hgdi, Halt>;

    /// 今選んでいるペンとブラシ。
    ///
    /// # Errors
    ///
    /// DC でないハンドル。
    fn selected(&mut self) -> Result<Selected, Halt>;

    /// オブジェクトを DC に選ぶ。
    ///
    /// # Errors
    ///
    /// 選べないオブジェクト。
    fn select(&mut self, object: Hgdi) -> Result<(), Halt>;

    /// 作ったオブジェクトを消す。
    fn delete(&mut self, object: Hgdi);
}

/// 扱わないレコードの中身で止まる。
fn refused() -> Halt {
    Halt::Refused(Gdi32Case::PlayedRecord.into())
}

/// 番号 `index` の作ったオブジェクト。
fn held(table: &[Option<Hgdi>], index: u16) -> Result<Hgdi, Halt> {
    table.get(usize::from(index)).copied().flatten().ok_or_else(refused)
}

/// レコードを順に行う。
fn steps(player: &mut dyn Player, program: &Program, table: &mut [Option<Hgdi>]) -> Result<(), Halt> {
    for step in &program.steps {
        match step {
            Step::Apply(command) => player.apply(command)?,
            Step::Create(object) => {
                let slot = table.iter_mut().find(|slot| slot.is_none()).ok_or_else(refused)?;
                *slot = Some(player.create(*object)?);
            }
            Step::Select(index) => player.select(held(table, *index)?)?,
            Step::Delete(index) => {
                let object = held(table, *index)?;
                let Selected { pen, brush } = player.selected()?;
                if object == pen || object == brush {
                    return Err(refused());
                }
                player.delete(object);
                if let Some(slot) = table.get_mut(usize::from(*index)) {
                    *slot = None;
                }
            }
        }
    }
    Ok(())
}

/// `program` を `player` に再生する。終わりに始めのペンとブラシを選び直して、作ったオブジェクトを消す。
///
/// # Errors
///
/// 描けない状態や、測っていないオブジェクトの使い方 (無い番号、選んでいる物の削除、表より多いオブジェクト)。
///
/// # 契約
/// - 後: 答えが `Ok` なら、ペンとブラシは始めのもので、作ったオブジェクトは残らない @test(crate::metafile::playing::tests::playing_leaves_the_selection_and_no_objects)
pub fn play(player: &mut dyn Player, program: &Program) -> Result<(), Halt> {
    let before = player.selected()?;
    let mut table = vec![None; usize::from(program.objects)];
    let played = steps(player, program, &mut table);
    player.select(before.pen)?;
    player.select(before.brush)?;
    for object in table.into_iter().flatten() {
        player.delete(object);
    }
    played
}
