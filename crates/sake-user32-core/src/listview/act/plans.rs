//! 組とキーの手順を、段の続きにする。

use super::{Act, Todo};
use crate::listview::keys::{self, Follow, Phase, Pressed};
use crate::listview::notice::Note;
use crate::listview::rows::Row;
use crate::listview::{Change, Plan, protocol};

pub(super) fn states(rows: &[Row]) -> Vec<u32> {
    let mut states = Vec::new();
    for row in rows {
        states.push(row.state);
    }
    states
}

/// 状態を変える手順の次。
pub(super) fn moves(moves: Vec<protocol::Move>) -> Vec<Todo> {
    let mut todos = Vec::new();
    for next in moves {
        todos.push(match next {
            protocol::Move::Changing(change) => Todo::Notify { note: Note::Changing(change), answer: true },
            protocol::Move::Asked { plan, counts } => Todo::Then(Act::Asked { plan, counts }),
            protocol::Move::Released { plan, counts } => Todo::Then(Act::Released { plan, counts }),
            protocol::Move::Commit { apply, told } => Todo::Then(Act::Commit { apply, told }),
            protocol::Move::Fail => Todo::Finish(0),
        });
    }
    todos
}

/// 親に尋ねながら組を順に行う段。
pub(super) fn starts(plans: Vec<Plan>) -> Vec<Todo> {
    let mut todos = Vec::new();
    for plan in plans {
        todos.push(Todo::Then(Act::Start { plan, counts: false }));
    }
    todos
}

/// キーの手順の段。
const fn todo_of(phase: Phase) -> Todo {
    Todo::Then(match phase {
        Phase::Change(target) => Act::Start { plan: Plan { target, release: None }, counts: false },
        Phase::Clear => Act::Clear,
        Phase::Release { item, then } => Act::Release { item, then },
        Phase::Follow(follow) => Act::Follow(follow),
    })
}

/// 起点を覚えて、キーの手順の段を作る。
///
/// # 契約
/// - 後: 起点を置き、手順の後に見せる段 @test(a_key_remembers_the_mark_and_shows_last)
#[must_use]
pub fn key_steps(mark: &mut Option<u32>, pressed: Pressed) -> Vec<Todo> {
    *mark = pressed.mark;
    let mut todos = Vec::new();
    for phase in pressed.phases {
        todos.push(todo_of(phase));
    }
    if let Some(item) = pressed.show {
        todos.push(Todo::Then(Act::Show(item)));
    }
    todos
}

/// ボタンの手順の段。
///
/// # 契約
/// - 後: 手順ごとに一つの段 @test(a_key_remembers_the_mark_and_shows_last)
#[must_use]
pub fn phase_steps(phases: Vec<Phase>) -> Vec<Todo> {
    let mut todos = Vec::new();
    for phase in phases {
        todos.push(todo_of(phase));
    }
    todos
}

/// フォーカスを外す CHANGING の答えを受けた後の段。親が拒めば移らない。
pub(super) fn unfocused(change: Change, follow: Follow, answer: u32) -> Vec<Todo> {
    if answer != 0 {
        return Vec::new();
    }
    let mut todos = vec![Todo::Then(Act::Commit { apply: change, told: change })];
    for phase in keys::released(follow) {
        todos.push(todo_of(phase));
    }
    todos
}
