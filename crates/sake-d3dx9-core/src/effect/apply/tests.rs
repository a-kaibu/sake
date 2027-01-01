use super::Grouping;
use super::calls::Call;
use super::{Lighting, Planner};
use crate::effect::written::{Patch, Values};
use crate::effect::{Parameter, Pass, Source, State, Table};

/// 単精度の 4 語の引数と、整数一つの引数。
fn table() -> Table {
    let color = Parameter { class: 1, kind: 3, rows: 1, columns: 4, bytes: 16, ..Parameter::default() };
    let size = Parameter { class: 0, kind: 2, rows: 1, columns: 1, bytes: 4, at: 4, ..Parameter::default() };
    Table { parameters: vec![color, size], top: vec![0, 1], ..Table::default() }
}

fn state(operation: u32, index: u32, value: u32) -> State {
    State { operation, index, value, source: Source::Own }
}

#[test]
fn material_and_lights_go_out_at_their_last_state() {
    let table = table();
    let values = Values::new(vec![1.0_f32.to_bits(), 2.0_f32.to_bits(), 3.0_f32.to_bits(), 4.0_f32.to_bits(), 3]);
    let planner = Planner { table: &table, values: &values, created: &[], grouping: Grouping::Passing };
    // MaterialDiffuse, PointSize, LightDiffuse[2], MaterialPower。
    let states = vec![state(127, 0, 0), state(60, 0, 1), state(133, 2, 0), state(131, 0, 1)];
    let mut lighting = Lighting::default();
    let calls = planner.pass(&Pass { states, ..Pass::default() }, &mut lighting).unwrap();
    let mut light = [0; 26];
    light[1..5].copy_from_slice(&values.all()[..4]);
    let mut material = [0; 17];
    material[..4].copy_from_slice(&values.all()[..4]);
    material[16] = 3.0_f32.to_bits();
    assert_eq!(calls, [Call::Render(154, 3.0_f32.to_bits()), Call::Light(2, light), Call::Material(material)]);
}

#[test]
fn commit_goes_parameter_by_parameter_in_reverse() {
    let table = table();
    let mut values = Values::new(vec![0, 0, 0, 0, 3]);
    let planner_states = vec![state(127, 0, 0), state(60, 0, 1), state(133, 2, 0), state(131, 0, 1)];
    let pass = Pass { states: planner_states, ..Pass::default() };
    values.store(4..5, vec![Patch { word: 4, bits: 7, ..Patch::WHOLE }]).unwrap();
    values.store(0..4, (0..4).map(|word| Patch { word, bits: 1, ..Patch::WHOLE }).collect()).unwrap();
    let planner = Planner { table: &table, values: &values, created: &[], grouping: Grouping::Passing };
    let calls = planner.commit(&pass, &mut Lighting::default()).unwrap();
    let kinds: Vec<u32> = calls.iter().map(|call| call.method(0).slot).collect();
    // 7 を書いた引数の材質と点の大きさ、次にもう一方のライトと材質。
    assert_eq!(kinds, [49, 57, 51, 49]);
}

proptest::proptest! {
    /// パスの状態の書く所は定数とサンプラーとテクスチャの状態だけで、描画の状態は書かない。
    #[test]
    fn only_constants_and_textures_are_stated(picks in proptest::collection::vec(0_usize..2, 0..8)) {
        let table = table();
        let values = Values::new(vec![0, 0, 0, 0, 3]);
        // PointSize、PixelShaderConstantF。
        let states: Vec<State> = picks.iter().map(|&pick| [state(60, 0, 1), state(160, 2, 0)][pick].clone()).collect();
        let planner = Planner { table: &table, values: &values, created: &[], grouping: Grouping::Passing };
        let calls = planner.stated(&Pass { states, ..Pass::default() }).unwrap();
        proptest::prop_assert_eq!(calls.len(), picks.iter().filter(|&&pick| pick != 0).count());
    }

    /// CommitChanges は書いた引数を使う状態だけを渡す。どれも書いていなければ何も呼ばない。
    #[test]
    fn commit_only_sends_what_uses_the_written_parameters(writes in proptest::collection::vec(0_usize..5, 0..8)) {
        let table = table();
        let mut values = Values::new(vec![0, 0, 0, 0, 3]);
        for at in &writes {
            values.store(*at..at.saturating_add(1), vec![Patch { word: u32::try_from(*at).unwrap(), bits: 1, ..Patch::WHOLE }]).unwrap();
        }
        let states = vec![state(127, 0, 0), state(60, 0, 1), state(133, 2, 0), state(131, 0, 1)];
        let planner = Planner { table: &table, values: &values, created: &[], grouping: Grouping::Passing };
        let calls = planner.commit(&Pass { states, ..Pass::default() }, &mut Lighting::default()).unwrap();
        let (color, size) = (writes.iter().any(|&at| at < 4), writes.contains(&4));
        proptest::prop_assert_eq!(calls.len(), usize::from(color).saturating_add(usize::from(size)).saturating_mul(2));
    }
}
