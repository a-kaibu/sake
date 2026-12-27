//! 覚えている文脈と、リストとテクスチャを共にする組。作る・消す・写す・組にする、の計算。

use crate::surface::Sharing;
use sake_geom::Size;
use sake_ordered::BTreeMap;

use sake_save::Save;

use crate::context::{Context, Matrices};
use crate::enable::{Group, Mask};
use crate::format::Number;
use crate::shared::Shared;
use crate::state::Groups as State;
use crate::texture::{Held as Texture, Pair, Textures};
use crate::surface::{Answer, Unmeasured, Usage, deleted, shared};

/// 文脈のハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct ContextHandle(pub u32);

/// 覚えている文脈。
#[derive(Clone, Debug, Save)]
pub struct Held {
    /// 作ったときの画素の形式。
    #[save(1)]
    format: Number,
    /// メモリ DC で作ったか。
    #[save(2)]
    memory: bool,
    /// リストとテクスチャを共にする組 (組を始めた文脈のハンドル)。
    #[save(3)]
    group: ContextHandle,
    /// 状態。初めて今のものにしたときに、その描く先の大きさで作る。
    #[save(4)]
    state: Option<Box<Context>>,
    /// 状態が、今のものにする前の wglCopyContext で作ったものか。範囲は初めて今のものにしたときに決まる。
    #[save(5, absent = false)]
    unplaced: bool,
}

/// プロセスの文脈の表。
pub type Contexts = BTreeMap<ContextHandle, Held>;

/// 組ごとに共にするもの。
pub type Groups = BTreeMap<ContextHandle, Shared>;

/// 一度も今のものにしていない文脈から写すことは測っていない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NeverCurrent;

impl Held {
    /// 作ったときの画素の形式。
    ///
    /// # 契約
    /// - 後: 作ったときの番号 @test(created_contexts_are_alone)
    #[must_use]
    pub const fn format(&self) -> Number {
        self.format
    }

    /// メモリ DC で作ったか。
    ///
    /// # 契約
    /// - 後: 作ったときの値 @test(created_contexts_are_alone)
    #[must_use]
    pub const fn memory(&self) -> bool {
        self.memory
    }

    /// 今のものにしたことがあれば、状態と、共にする組。
    ///
    /// # 契約
    /// - 拒む: 状態の無い文脈は `None`
    /// - 後: 状態と組 @test(random_calls_keep_the_table)
    pub fn state(&mut self) -> Option<(&mut Context, ContextHandle)> {
        Some((self.state.as_deref_mut()?, self.group))
    }

    /// 幅 `width` 高さ `height` の面の描く先で、今のものにする。
    ///
    /// # 契約
    /// - 後: 状態がある。初めて今のものにするときの範囲は面いっぱいで、今のものにする前の写しで作った状態も同じ。ラスタの位置の縦は面の一番下 @test(copies_are_placed_when_first_made_current)
    #[flux_rs::spec(fn(&mut Self, Size<u32>))]
    pub fn make_current(&mut self, Size { width, height }: Size<u32>) {
        let unplaced = core::mem::take(&mut self.unplaced);
        if let Some(copied) = self.state.as_mut().filter(|_| unplaced) {
            copied.groups.place(Size { width, height });
        }
        let format = self.format.format();
        let state = self.state.get_or_insert_with(|| Box::new(Context::new(format, Size { width, height })));
        state.groups.current.raster.lower(height);
    }
}

/// 文脈を作って表に足す。ハンドルは `next` から順に配る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 自分だけの組の、状態の無い文脈 @test(created_contexts_are_alone)
pub fn create(contexts: &mut Contexts, next: &mut u32, format: Number, memory: bool) -> Option<ContextHandle> {
    let handle = ContextHandle(*next);
    *next = next.checked_add(1)?;
    contexts.insert(handle, Held { format, memory, group: handle, state: None, unplaced: false });
    Some(handle)
}

/// `usage` の使われ方の文脈 `handle` を消す (wglDeleteContext)。
///
/// # 契約
/// - 後: [`deleted`] の答え。値が 1 なら表から消え、テクスチャを手放し、文脈の無くなった組も消える @test(random_calls_keep_the_table)
pub fn delete(contexts: &mut Contexts, groups: &mut Groups, handle: ContextHandle, usage: Usage) -> Answer {
    let answer = deleted(usage, contexts.contains_key(&handle));
    if answer.value != 0 && let Some(Held { group, state, .. }) = contexts.remove(&handle) {
        if let (Some(mut state), Some(shared)) = (state, groups.get_mut(&group)) {
            state.textures.release(shared);
            shared.shaders.release(state.program);
        }
        if contexts.values().all(|held| held.group != group) {
            groups.remove(&group);
        }
    }
    answer
}

/// 写し先の欄に、写し元の状態の組 `mask` と単位ごとのテクスチャの値 `held` を置く。
///
/// 文脈を丸ごと借りずに欄ごとに受けるのは、Flux が `Box` の中身の借り直しを検査できないため。
fn place(groups: &mut State, textures: &mut Textures, matrices: &mut Matrices, copied: &State, mask: Mask, held: [Pair<Texture>; 2]) {
    let texture = mask.has(Group::Texture);
    if texture {
        Context::trade_to(groups, textures, matrices, copied.other.active);
    }
    groups.restore(copied, mask);
    if texture {
        // 名前と値だけが写る。写し先の今のテクスチャは替わらない。
        let [first, second] = held;
        textures.held = first;
        textures.switch_unit();
        textures.held = second;
        textures.switch_unit();
    }
}

/// 文脈 `from` の状態の組 `mask` を文脈 `to` に写す。どちらも表にあり、使われ方は [`crate::surface::copied`] が 1 を返すもの。
///
/// # 契約
/// - 拒む: 一度も今のものにしていない `from` は [`NeverCurrent`]
/// - 後: 写し先の状態の組は写し元と同じ。テクスチャは名前と値だけが写る @test(copies_are_placed_when_first_made_current)
pub fn copy(contexts: &mut Contexts, from: ContextHandle, to: ContextHandle, mask: Mask) -> Result<(), NeverCurrent> {
    let (copied, first, second) = contexts.get(&from).and_then(|source| source.state.as_ref()).map(|state| (state.groups, state.textures.held, state.textures.other_bound().held)).ok_or(NeverCurrent)?;
    if let Some(target) = contexts.get_mut(&to) {
        let format = target.format.format();
        target.unplaced |= target.state.is_none();
        if target.state.is_none() {
            target.state = Some(Box::new(Context::new(format, Size { width: 0, height: 0 })));
        }
        // 上で必ず置いている。`if let` で書くと Flux が合流点を検査できない。
        for state in target.state.as_mut_slice() {
            place(&mut state.groups, &mut state.textures, &mut state.matrices, &copied, mask, [first, second]);
        }
    }
    Ok(())
}

/// 文脈 `to` に、文脈 `from` のリストとテクスチャを使わせる (wglShareLists)。
///
/// # 契約
/// - 拒む: 同じ文脈どうしは [`Unmeasured`]
/// - 後: [`shared`] の答え。値が 1 なら `to` は `from` の組になり、`to` の元の組の共にするものは消える @test(random_calls_keep_the_table)
pub fn share(contexts: &mut Contexts, groups: &mut Groups, from: ContextHandle, to: ContextHandle) -> Result<Answer, Unmeasured> {
    let group = |context: ContextHandle| contexts.get(&context).map(|held| held.group);
    let (source, other) = (group(from), group(to));
    let joined = contexts.iter().any(|(handle, held)| *handle != to && Some(held.group) == other) || other.and_then(|group| groups.get(&group)).is_some_and(|shared| !shared.textures.is_empty() || !shared.lists.is_empty());
    let answer = shared(Sharing { known: source.is_some() && other.is_some(), same: from == to, joined })?;
    if let (1, Some(group), Some(held)) = (answer.value, source, contexts.get_mut(&to)) {
        groups.remove(&core::mem::replace(&mut held.group, group));
    }
    Ok(answer)
}

#[cfg(test)]
mod tests;
