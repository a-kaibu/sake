//! ゲストの関数を呼ぶ頼み。関数の番地を受け取る API (cabinet の pfnalloc・pfnread など) が、呼んで戻りを受け取る。

use sake_core::end::Broken;
use sake_save::Save;

use crate::args::ComObject;
use crate::guest::{Guest, Va};
use crate::step::{Ask, Halt};
use crate::word::Word;

#[cfg(test)]
mod tests;

/// ゲストの関数の引数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Argument {
    /// 値。
    Value(u32),
    /// 番地の幅の値 (LPARAM など)。32 ビットの関数へは下の 32 ビットに収まる値だけを渡せる。
    LongPtr(u64),
    /// 倍精度の小数のビット列。32 ビットの関数へは下の語が先の二語、x64 の関数へは一つの引数 (初めの四つは XMM レジスタ)。
    Double(u64),
    /// スタックに置く中身。引数はそのアドレスで、戻った後の中身を読み戻す。形は 32bit と x64 で同じ (文字列や、番地を持たない構造体)。
    Block(Vec<u8>),
}

/// ゲストの関数 `target` を `args` で呼ぶ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Invoke {
    /// 呼ぶ関数の番地。
    pub target: u32,
    /// 引数 (左から)。
    pub args: Vec<Argument>,
}

impl Invoke {
    /// 番地の幅が `word` のプログラムのオブジェクト `this` の今の関数の表の `slot` 番目を、`this` と `rest` で呼ぶ頼み。
    ///
    /// # Errors
    ///
    /// 表を読めなければ access violation。4 GB 以上の番地の表と関数は、この実行のプログラムには無い。
    pub fn method(guest: &mut Guest<'_>, (this, word): (ComObject, Word), slot: Slot, rest: Vec<Argument>) -> Result<Self, Halt> {
        let table = pointer(guest, this.0, word)?;
        let target = pointer(guest, table.wrapping_add(slot.0.wrapping_mul(word.size())), word)?;
        let mut args = vec![Argument::Value(this.0)];
        args.extend(rest);
        Ok(Self { target, args })
    }
}

/// `at` に置かれた `word` 幅の番地。
pub(crate) fn pointer(guest: &mut Guest<'_>, at: u32, word: Word) -> Result<u32, Halt> {
    match word {
        Word::Narrow => Ok(u32::from_le_bytes(guest.read::<4>(Va::new(at))?)),
        Word::Wide => u32::try_from(u64::from_le_bytes(guest.read::<8>(Va::new(at))?)).map_err(|_| Halt::Broken(Broken::State("4 GB 以上の番地のオブジェクト"))),
    }
}

/// 関数の表の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot(pub u32);

impl Slot {
    /// IUnknown の QueryInterface。
    pub const QUERY_INTERFACE: Self = Self(0);
    /// IUnknown の AddRef。
    pub const ADD_REF: Self = Self(1);
    /// IUnknown の Release。
    pub const RELEASE: Self = Self(2);
    /// IClassFactory の CreateInstance。
    pub const CREATE_INSTANCE: Self = Self(3);
}

/// 呼んだ関数の戻り。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Returned {
    /// 戻り値。
    pub value: u32,
    /// [`Argument::Block`] で渡した中身を、引数の順に読み戻したもの。
    pub blocks: Vec<Vec<u8>>,
}

/// 呼んだスレッドの最後のエラーを `error` (番号) にしてから (`None` なら変えずに)、ゲストの関数を呼ぶ頼み。呼び返しの前に
/// 最後のエラーを変える API が使う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reporting {
    /// 呼ぶ前に置く最後のエラーの番号。
    pub error: Option<u32>,
    /// 呼ぶ関数。
    pub invoke: Invoke,
}

impl Ask for Reporting {
    type Reply = Returned;
}

impl Ask for Invoke {
    type Reply = Returned;
}

/// float を ST(0) で返すゲストの関数を呼ぶ頼み。戻り値は単精度のビット。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Floating(pub Invoke);

impl Ask for Floating {
    type Reply = Returned;
}

/// [`Invoke`] と同じだが、呼ばれた関数の中で起きた例外を、呼んだ API が受け止める頼み (資源の列挙の呼び返しなど)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guarded(pub Invoke);

impl Ask for Guarded {
    type Reply = Returned;
}

impl From<Invoke> for Guarded {
    fn from(invoke: Invoke) -> Self {
        Self(invoke)
    }
}
