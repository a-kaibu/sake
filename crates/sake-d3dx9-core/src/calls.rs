//! d3dx9 の計算の関数。ゲストの引数を読み、crate の純粋な規則で計算して、答えをゲストに書き、起きた例外の旗をスレッドの CPU に残す。

use sake_core::end::Broken;
use sake_cpu::Cpu;
use sake_cpu::f80::F80;
use sake_float::{Floats, Raised, Single};
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Answer, Halt, Step};

use crate::address::Stride;
use crate::cases::D3dx9Case;
use crate::layout::{Arrays, laid_apart};
use crate::matrix::{self, Matrix};
use crate::vector::{self, Route};

mod asks;
mod assemble;
mod cameras;
mod constants;
mod counted;
mod fill;
mod load;
mod matrices;
mod outside;
mod picture;
mod planes;
mod profile;
mod saving;
mod shader;
mod stack;
mod target;
mod texfile;
mod texture;
#[cfg(test)]
mod tests;
mod vectors;

pub use asks::{Face, Need};
pub use assemble::*;
pub use cameras::*;
pub use constants::*;
pub use counted::{Counted, Table};
pub use fill::*;
pub use load::{LoadFromFile, LoadFromFileInMemory, LoadFromMemory, LoadFromResource, LoadFromSurface, Loading, Locked, blocks_made, write_rows};
pub use matrices::*;
pub use outside::{Ansi, Letters, Text, Unopened, Wide};
pub use picture::*;
pub use planes::*;
pub use profile::*;
pub use saving::{SaveSurface, SaveTexture, Saving};
pub use shader::*;
pub use stack::*;
pub use target::Target;
pub use texfile::{CubeTextureFromFile, CubeTextureFromFileEx, CubeTextureFromFileInMemory, CubeTextureFromFileInMemoryEx, CubeTextureFromResource, CubeTextureFromResourceEx, TextureFromFile, TextureFromFileEx, TextureFromFileInMemory, TextureFromFileInMemoryEx, TextureFromResource, TextureFromResourceEx, Texturing, VolumeTextureFromFile, VolumeTextureFromFileEx, VolumeTextureFromFileInMemory, VolumeTextureFromFileInMemoryEx, VolumeTextureFromResource, VolumeTextureFromResourceEx};
pub use texture::{CheckCubeTextureRequirements, CheckTextureRequirements, CheckVolumeTextureRequirements, CreateCubeTexture, CreateTexture, CreateVolumeTexture};
pub use vectors::*;

/// 計算の関数の借りる状態。
pub struct Math<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだスレッドの CPU の状態。スレッドの状態が無ければ `None`。
    pub cpu: Option<&'a mut Cpu>,
}

/// ゲストの COM の物 `object` の仮想関数 `number` の番地 (32 ビット)。
///
/// # 契約
/// - 拒む: 物か仮想関数の表を読めなければ access violation
/// - 後: 表の `number` 番目の語 @test(tests::a_method_is_read_from_the_table)
pub(crate) fn method(guest: &mut Guest<'_>, object: u32, number: u32) -> Result<u32, Halt> {
    let [table] = guest.words(Va::new(object))?;
    let [target] = guest.words(Va::new(Stride { base: table, step: 4 }.at(number)))?;
    Ok(target)
}

/// 成り立つはずのことが成り立たずに止まる。
pub(crate) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 値 `value` を返して終わる。
///
/// # 契約
/// - 後: 最後のエラーを変えない答え @test(tests::an_answer_keeps_the_last_error)
pub(crate) const fn done<N>(value: u32) -> Result<Step<Need, N>, Halt> {
    Ok(Step::Done(Answer::new(value)))
}

/// ゲストの物 `object` の `number` 番目の方法を呼んで、`next` で待つ。
///
/// # 契約
/// - 拒む: [`method`] と同じ
/// - 後: 物を最初の引数にした呼び出し @test(tests::a_method_is_called_on_its_object)
pub(crate) fn call<N>(state: &mut Math<'_>, (object, number): (u32, u32), rest: Vec<Argument>, next: N) -> Result<Step<Need, N>, Halt> {
    let target = method(&mut state.guest, object, number)?;
    let mut args = vec![Argument::Value(object)];
    args.extend(rest);
    Ok(Step::Ask(Need::Call(Invoke { target, args }), next))
}

/// 扱わない使い方で止まる。
pub(crate) fn refused(case: D3dx9Case) -> Halt {
    Halt::Refused(case.into())
}

/// `from` からの `N` 語を読む。
///
/// # 契約
/// - 拒む: 触れられなければ access violation
/// - 後: 小さい方からのバイトの並びの語 @test(tests::a_product_is_written_over_its_input)
pub(crate) fn read_words<const N: usize>(guest: &mut Guest<'_>, from: Va) -> Result<[u32; N], Halt> {
    let mut bytes = [[0; 4]; N];
    guest.read_into(from, bytes.as_flattened_mut())?;
    Ok(bytes.map(u32::from_le_bytes))
}

impl Math<'_> {
    /// 呼んだスレッドの CPU の状態。
    fn cpu(&mut self) -> Result<&mut Cpu, Halt> {
        self.cpu.as_deref_mut().ok_or(Halt::Broken(Broken::State("計算の関数を呼んだスレッドの状態が無い")))
    }

    /// 呼んだスレッドの浮動小数点の計算の環境 (MXCSR の丸め方と x87 の制御語)。
    ///
    /// # 契約
    /// - 拒む: どちらかの例外を隠していなければ [`D3dx9Case::UnmaskedFloats`]
    /// - 後: スレッドの丸め方と精度の、例外の起きていない環境 @test(tests::unmasked_exceptions_stop)
    fn floats(&mut self) -> Result<Floats, Halt> {
        Floats::of(self.cpu()?).ok_or_else(|| refused(D3dx9Case::UnmaskedFloats))
    }

    /// 計算で起きた例外の旗を、呼んだスレッドの CPU に足す。
    fn settle(&mut self, raised: Raised) -> Result<(), Halt> {
        raised.settle(self.cpu()?);
        Ok(())
    }

    /// 呼んだスレッドの xmm5 と xmm6 の上の二つの欄 (単精度のビット)。欄の順に、xmm5 の二つと xmm6 の二つ。
    fn upper_lanes(&mut self) -> Result<[u32; 4], Halt> {
        let [.., fifth, sixth, _] = self.cpu()?.sse.xmm;
        let upper = |register: u128| {
            let [_, _, _, _, _, _, _, _, a, b, c, d, e, f, g, h] = register.to_le_bytes();
            [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])]
        };
        let ([a, b], [c, d]) = (upper(fifth), upper(sixth));
        Ok([a, b, c, d])
    }

    /// 単精度の値 `bits` を x87 の登録に積む (float を返す関数の答え)。
    ///
    /// # 契約
    /// - 拒む: 積む先が空きでなければ `Broken`
    /// - 後: ST(0) が `bits` の値 @test(sake::guests dxmath::the_default_host_matches_windows)
    fn push_single(&mut self, bits: u32) -> Result<(), Halt> {
        let fpu = &mut self.cpu()?.fpu;
        if !fpu.room() {
            return Err(Halt::Broken(Broken::State("float を返す x87 の登録に空きが無い")));
        }
        fpu.push(F80::from_f32_bits(bits).value);
        Ok(())
    }

    /// 例外の旗を残し、答え `values` を番地 `out` へ書く。
    fn store<const N: usize>(&mut self, out: Va, values: [Single; N]) -> Result<(), Halt> {
        self.settle(Raised::of(&values))?;
        self.guest.write(out, values.map(|value| value.bits().to_le_bytes()).as_flattened())
    }

    /// 答え `values` を場所 `out` へ書き、その番地を返す答え。
    fn answer<const N: usize>(&mut self, out: Target<N>, values: [Single; N]) -> Result<Answer, Halt> {
        self.store(out.at(), values)?;
        Ok(Answer::new(out.at().get()))
    }

    /// 呼んだスレッドの計算の環境で `rule` を計算し、答えを場所 `out` へ書く。
    fn compute<F: FnOnce(Floats) -> [Single; N], const N: usize>(&mut self, out: Target<N>, rule: F) -> Result<Answer, Halt> {
        let floats = self.floats()?;
        self.answer(out, rule(floats))
    }
}

/// 並びの要素を一つずつ `rule` で変換する。
///
/// # 契約
/// - 拒む: 並びが答えと重なる使い方 ([`D3dx9Case::OverlappedOut`]) と、隠していない浮動小数点の例外なら止まる
/// - 後: `count` 個の要素を前から順に変換して書き、答えは答えの並びの番地。長い並びは先頭をまとめて計算する順で変換する @test(tests::arrays_are_transformed_element_by_element)
/// - 失敗: 変えうる math — 前の要素の答えを書いた後で止まる
fn transform_each<const I: usize, const O: usize>(
    mut math: Math<'_>,
    (out, out_step, input, in_step, matrix, count): (Va, DataLength, Va, DataLength, Va, DataLength),
    rule: fn([Single; I], &Matrix, Route) -> [Single; O],
) -> Result<Answer, Halt> {
    let alone = Route::of(matrix);
    let words = read_words(&mut math.guest, matrix)?;
    if !laid_apart::<I, O>(Arrays { out, out_step: out_step.0, input, in_step: in_step.0 }, count.0) {
        return Err(refused(D3dx9Case::OverlappedOut));
    }
    let floats = math.floats()?;
    let matrix = matrix::read(floats, words);
    let bulk = vector::bulk(count.0);
    for index in 0..count.0 {
        let from = Va::new(Stride { base: input.get(), step: in_step.0 }.at(index));
        let to = Va::new(Stride { base: out.get(), step: out_step.0 }.at(index));
        let element: [u32; I] = read_words(&mut math.guest, from)?;
        let moved = rule(floats.singles(element), &matrix, if index < bulk { Route::Bulk } else { alone });
        math.store(to, moved)?;
    }
    Ok(Answer::new(out.get()))
}
