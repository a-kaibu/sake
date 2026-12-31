use super::calls::Call;
use super::{Lighting, Planner};
use crate::effect::written::Values;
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
    let planner = Planner { table: &table, values: &values, created: &[] };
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
