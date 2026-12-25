//! プロパティの並びの、任意の番号についての性質。

use super::{Prop, taken};

/// 任意の三つのプロパティ (アトムは互いに違う) と任意の番号: 在れば、その所に最後のものが入って一つ減り、無ければ何も変わらない。
#[kani::proof]
#[kani::unwind(5)]
fn user_prop_taken() {
    let atoms: [u16; 3] = kani::any();
    kani::assume(atoms[0] != atoms[1] && atoms[1] != atoms[2] && atoms[0] != atoms[2]);
    let before = atoms.map(|atom| Prop { atom, data: kani::any(), named: kani::any() });
    let (mut props, atom): (Vec<Prop>, u16) = (before.to_vec(), kani::any());
    let got = taken(&mut props, atom);
    match atoms.iter().position(|one| *one == atom) {
        Some(index) => {
            assert!(got == Some(before[index]) && props.len() == 2);
            for at in 0..2 {
                assert!(props[at] == before[if at == index { 2 } else { at }]);
            }
        }
        None => assert!(got.is_none() && props.len() == 3 && props[0] == before[0] && props[1] == before[1] && props[2] == before[2]),
    }
}
