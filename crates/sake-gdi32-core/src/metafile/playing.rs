//! WMF の再生 (`PlayMetaFile`)。レコードの順に DC の状態を変えて描き、作ったオブジェクトの表を持つ。
//!
//! 再生の後は、始めに選んでいたペンとブラシを選び直し、作ったオブジェクトを消す (guest/playmeta.golden の pen と brush)。
//! 写像や色などの DC の値は、レコードが置いたまま残る。

use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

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

    /// `SaveDC` で積んである状態の数。
    ///
    /// # Errors
    ///
    /// DC でないハンドル。
    fn depth(&mut self) -> Result<usize, Halt>;

    /// オブジェクトを DC に選ぶ。
    ///
    /// # Errors
    ///
    /// 選べないオブジェクト。
    fn select(&mut self, object: Hgdi) -> Result<(), Halt>;

    /// 作ったオブジェクトを消す。
    fn delete(&mut self, object: Hgdi);
}

/// `PlayMetaFile` の描き先: [`Player`] と、再生するファイルの中身。
pub trait Stage: Player {
    /// 閉じた WMF `file` のバイト列。WMF でないハンドルは `None`。
    fn windows_bytes(&self, file: Hgdi) -> Option<&[u8]>;

    /// 描き先が DC か。
    fn is_dc(&mut self) -> bool;
}

/// `PlayMetaFile` の答え: WMF のレコードを再生して TRUE。閉じた WMF でないハンドルは ERROR_INVALID_HANDLE で FALSE、DC でない
/// ハンドルは最後のエラーを変えずに FALSE (guest/playstate.golden)。再生の後の状態は [`play`]。
///
/// # Errors
///
/// 読めないレコード、描けない状態、DC と WMF の両方が違うハンドル (測っていない)。
///
/// # 契約
/// - 後: 値は TRUE か FALSE @test(crate::metafile::playing::tests::playing_a_file_answers_by_its_kind)
pub fn answer(stage: &mut dyn Stage, file: Hgdi) -> Result<Answer, Halt> {
    let held = stage.windows_bytes(file).map(|bytes| (records::starts_broken(bytes), records::read(bytes)));
    match (held, stage.is_dc()) {
        (None, false) => Err(refused()),
        (None, true) => Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)),
        (Some(_), false) | (Some((true, _)), true) => Ok(Answer::new(FALSE)),
        (Some((false, program)), true) => {
            let program = program.ok_or_else(refused)?;
            Ok(Answer::new(if play(stage, &program)? { TRUE } else { FALSE }))
        }
    }
}

/// 扱わないレコードの中身で止まる。
fn refused() -> Halt {
    Halt::Refused(Gdi32Case::PlayedRecord.into())
}

/// 番号 `index` の作ったオブジェクト。無い番号は何も指さない。
fn held(table: &[Option<Hgdi>], index: u16) -> Option<Hgdi> {
    table.get(usize::from(index)).copied().flatten()
}

/// レコードを 1 つ行う。
fn perform<P: Player + ?Sized>(player: &mut P, step: &Step, table: &mut [Option<Hgdi>]) -> Result<(), Halt> {
    match step {
        Step::Apply(command) => player.apply(command)?,
        // 表に空きが無ければ作らない (guest/playstate.golden の no.slots)。
        Step::Create(object) => {
            if let Some(slot) = table.iter_mut().find(|slot| slot.is_none()) {
                *slot = Some(player.create(*object)?);
            }
        }
        // 無い番号の選択と削除は何もしない (同じ golden の select.missing と delete.missing)。
        Step::Select(index) => {
            if let Some(object) = held(table, *index) {
                player.select(object)?;
            }
        }
        Step::Delete(index) => {
            if let Some(object) = held(table, *index) {
                player.delete(object);
                if let Some(slot) = table.get_mut(usize::from(*index)) {
                    *slot = None;
                }
            }
        }
    }
    Ok(())
}

/// レコードを順に行う。再生を始める前に積んだ状態を戻した後は、次のレコードで止めて偽 (同じ golden の below.once と
/// restore.twice)。
fn steps<P: Player + ?Sized>(player: &mut P, program: &Program, table: &mut [Option<Hgdi>]) -> Result<bool, Halt> {
    let start = player.depth()?;
    for step in &program.steps {
        if player.depth()? < start {
            return Ok(false);
        }
        perform(player, step, table)?;
    }
    Ok(true)
}

/// `program` を `player` に再生する。終わりに始めのペンとブラシを選び直して、作ったオブジェクトを消す。止めずに終われば真。
///
/// # Errors
///
/// 描けない状態や、測っていないオブジェクトの使い方。
///
/// # 契約
/// - 後: 答えが `Ok` なら、ペンとブラシは始めのもので、作ったオブジェクトは残らない @test(crate::metafile::playing::tests::playing_leaves_the_selection_and_no_objects)
pub fn play<P: Player + ?Sized>(player: &mut P, program: &Program) -> Result<bool, Halt> {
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
