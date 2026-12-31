use super::parse;
use crate::effect::{Source, Table};

/// guest/d3dxfxpass.c の記録した効果 `name`。
fn measured(name: &str) -> Table {
    let text = include_str!("../../../../../guest/d3dxfxpassdata.h");
    let block = text.split("static const DWORD ").find(|block| block.starts_with(name)).and_then(|block| block.split_once('{')).and_then(|(_, rest)| rest.split_once('}'));
    let words = block.map_or("", |(words, _)| words).split(',').filter_map(|word| u32::from_str_radix(word.trim().trim_start_matches("0x").trim_end_matches('u'), 16).ok());
    let bytes: Vec<u8> = words.flat_map(u32::to_le_bytes).collect();
    parse(&bytes).unwrap_or_default()
}

#[test]
fn pass_and_sampler_states_keep_their_order_and_sources() {
    let table = measured("PASS_STATES");
    let states = table.techniques.first().and_then(|technique| technique.passes.first()).map_or_else(Vec::new, |pass| pass.states.clone());
    let operations: Vec<u32> = states.iter().map(|state| state.operation).collect();
    assert_eq!(operations, [0, 1, 13, 6, 7, 18, 16, 9, 27, 73, 178, 164, 103, 105, 116, 166, 112]);
    let expressions: Vec<u32> = states.iter().filter(|state| matches!(state.source, Source::Expression(_))).map(|state| state.operation).collect();
    assert_eq!(expressions, [18, 9, 27]);
    let sampler = table.parameters.iter().find(|parameter| !parameter.states.is_empty());
    let sampled: Vec<u32> = sampler.map_or_else(Vec::new, |parameter| parameter.states.iter().map(|state| state.operation).collect());
    assert_eq!(sampled, [164, 170, 169, 165, 174, 168, 172]);
}

#[test]
#[ignore]
fn show_shaders() {
    let table = super::parse(&std::fs::read("/tmp/shaders.bin").unwrap()).unwrap();
    for (i, p) in table.techniques[0].passes.iter().enumerate() {
        println!("pass {i} vs {:?} ps {:?}", p.vertex, p.pixel);
        for s in &p.states { println!("  op {} idx {} {:?}", s.operation, s.index, matches!(s.source, crate::effect::Source::Own)); }
    }
    for (i, s) in table.shaders.iter().enumerate() {
        println!("shader {i} vertex {}", s.vertex);
        let words: Vec<u32> = s.code.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        for item in crate::shader::items(&words) {
            if item.token & 0xffff == 0xfffe {
                let tag = item.tail.first().map(|t| String::from_utf8_lossy(&t.to_le_bytes()).into_owned());
                println!("  comment {tag:?}");
                let bytes: Vec<u8> = item.tail[1..].iter().flat_map(|w| w.to_le_bytes()).collect();
                if tag.as_deref() == Some("CTAB") {
                    let t = crate::constants::read(&bytes).unwrap();
                    for &top in &t.top { let c = &t.constants[top]; println!("    {} set {} reg {} n {} class {} {}x{} el {}", String::from_utf8_lossy(crate::constants::name(&bytes, c.name).unwrap()), c.set, c.index, c.registers, c.shape.class, c.shape.rows, c.shape.columns, c.shape.elements); }
                }
                if tag.as_deref() == Some("PRES") {
                    for p in crate::shader::items(&item.tail[1..]) { if p.token & 0xffff == 0xfffe { let n = p.tail.first().map(|t| String::from_utf8_lossy(&t.to_le_bytes()).into_owned()); println!("    pres part {n:?} {}", p.tail.len());
                        let b: Vec<u8> = p.tail[1..].iter().flat_map(|w| w.to_le_bytes()).collect();
                        if n.as_deref() == Some("CTAB") { let t = crate::constants::read(&b).unwrap(); for &top in &t.top { let c=&t.constants[top]; println!("      {} set {} reg {} n {}", String::from_utf8_lossy(crate::constants::name(&b, c.name).unwrap()), c.set, c.index, c.registers); } }
                        if n.as_deref() == Some("PRSI") || n.as_deref() == Some("FXLC") { println!("      {:x?}", &p.tail[1..]); }
                    } }
                }
            }
        }
    }
}
