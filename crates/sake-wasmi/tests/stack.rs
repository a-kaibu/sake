//! 翻訳したブロックを動かす wasmi が、命令の数に比例してスタックを使わないこと。
//!
//! wasmi は命令ごとの関数から次の命令の関数へ末尾で飛ぶ。飛びが普通の呼び出しに作られた命令が一つでもあれば、繰り返しの中で
//! 一回ごとにスタックが伸びる。翻訳したブロックが使う種類の命令を全て並べた繰り返しを、小さいスタックの上で回して確かめる。

use wasmi::{Engine, Func, Linker, Module, Store};

/// 実行に渡すスタックの大きさ (バイト)。
const STACK: usize = 512 * 1024;
/// 繰り返しの数。一回に 8 バイトでも伸びれば [`STACK`] の 3 倍になる。
const ROUNDS: u32 = 200_000;

/// 二つの値から一つを作る命令。整数の割り算は、割る数を 0 でない奇数にする。
const INTEGER: [&str; 15] = ["add", "sub", "mul", "div_u", "div_s", "rem_u", "rem_s", "and", "or", "xor", "shl", "shr_u", "shr_s", "rotl", "rotr"];
/// 整数を比べる命令。
const COMPARE: [&str; 10] = ["eq", "ne", "lt_u", "lt_s", "gt_u", "gt_s", "le_u", "le_s", "ge_u", "ge_s"];
/// 浮動小数点数の、二つの値から一つを作る命令。
const FLOAT: [&str; 7] = ["add", "sub", "mul", "div", "min", "max", "copysign"];
/// 浮動小数点数の、一つの値から一つを作る命令。
const FLOAT_ONE: [&str; 7] = ["abs", "neg", "ceil", "floor", "trunc", "nearest", "sqrt"];
/// 浮動小数点数を比べる命令。
const FLOAT_COMPARE: [&str; 6] = ["eq", "ne", "lt", "gt", "le", "ge"];
/// 128 ビットの値の、二つの値から一つを作る命令。
const VECTOR: [&str; 26] = [
    "i8x16.add", "i8x16.sub", "i8x16.add_sat_u", "i8x16.sub_sat_s", "i8x16.avgr_u", "i8x16.min_u", "i8x16.eq", "i8x16.narrow_i16x8_u", "i8x16.swizzle",
    "i16x8.add", "i16x8.mul", "i16x8.max_s", "i16x8.gt_s", "i16x8.extmul_low_i8x16_u", "i32x4.add", "i32x4.mul", "i32x4.eq", "i32x4.dot_i16x8_s",
    "i64x2.add", "f32x4.add", "f32x4.mul", "f32x4.div", "f64x2.add", "f64x2.mul", "v128.and", "v128.xor",
];

/// 整数の幅 `bits` の命令を、値と値・値と定数・定数と値の三つの形で並べる (実行器は形ごとに別の関数を持つ)。
fn integers(body: &mut String, bits: &str) {
    let (a, b) = (format!("(local.get $a{bits})"), format!("(i{bits}.or (local.get $b{bits}) (i{bits}.const 1))"));
    let constant = format!("(i{bits}.const 13)");
    for (left, right) in [(&a, &b), (&a, &constant), (&constant, &b)] {
        for name in INTEGER {
            // 符号付きの割り算は、最小の値を -1 で割ると止まるので、左の値を負にしない。
            let left = if name.ends_with("_s") { format!("(i{bits}.shr_u {left} (i{bits}.const 1))") } else { left.clone() };
            *body += &format!("(local.set $a{bits} (i{bits}.{name} {left} {right}))\n");
        }
        for name in COMPARE {
            *body += &format!("(local.set $c (i{bits}.{name} {left} {right}))\n");
            *body += &format!("(if (i{bits}.{name} {left} {right}) (then (local.set $c (i32.const 5))))\n");
            *body += &format!("(block $out (br_if $out (i{bits}.{name} {left} {right})) (local.set $c (i32.const 6)))\n");
            *body += &format!("(local.set $a{bits} (select {left} {right} (i{bits}.{name} {left} {right})))\n");
        }
    }
    for name in ["clz", "ctz", "popcnt", "extend8_s", "extend16_s"] {
        *body += &format!("(local.set $b{bits} (i{bits}.{name} (local.get $a{bits})))\n");
    }
    *body += &format!("(local.set $c (i{bits}.eqz (local.get $a{bits})))\n");
    for width in ["8", "16"] {
        *body += &format!("(i{bits}.store{width} (i32.const 64) (local.get $a{bits}))\n");
        for sign in ["u", "s"] {
            *body += &format!("(local.set $b{bits} (i{bits}.load{width}_{sign} (local.get $at)))\n");
        }
    }
}

/// 浮動小数点数の幅 `bits` の命令を並べる。
fn floats(body: &mut String, bits: &str) {
    let (x, y, constant) = (format!("(local.get $x{bits})"), format!("(local.get $y{bits})"), format!("(f{bits}.const 1.5)"));
    for (left, right) in [(&x, &y), (&x, &constant), (&constant, &y)] {
        for name in FLOAT {
            *body += &format!("(local.set $x{bits} (f{bits}.{name} {left} {right}))\n");
        }
        for name in FLOAT_COMPARE {
            *body += &format!("(local.set $c (f{bits}.{name} {left} {right}))\n");
            *body += &format!("(block $out (br_if $out (f{bits}.{name} {left} {right})) (local.set $c (i32.const 7)))\n");
        }
    }
    for name in FLOAT_ONE {
        *body += &format!("(local.set $y{bits} (f{bits}.{name} {x}))\n");
    }
    for from in ["32", "64"] {
        *body += &format!("(local.set $y{bits} (f{bits}.convert_i{from}_s (local.get $a{from})))\n");
        *body += &format!("(local.set $a{from} (i{from}.trunc_sat_f{bits}_s {x}))\n");
    }
}

/// 値の型 `kind` の局所変数 `name` の読み書き (番地が定数の形と、変数の形)。
fn memory(body: &mut String, kind: &str, name: &str) {
    for at in ["(i32.const 128)", "(local.get $at)"] {
        *body += &format!("({kind}.store offset=16 {at} (local.get {name}))\n");
        *body += &format!("(local.set {name} ({kind}.load offset=16 {at}))\n");
    }
    *body += &format!("(global.set {name}g (local.get {name}))\n(local.set {name} (global.get {name}g))\n");
}

/// 全ての種類の命令を並べた繰り返しの module。`run(回数)` は、回した回数を返す。
fn module() -> String {
    let mut body = String::new();
    for bits in ["32", "64"] {
        integers(&mut body, bits);
        floats(&mut body, bits);
        memory(&mut body, &format!("i{bits}"), &format!("$a{bits}"));
        memory(&mut body, &format!("f{bits}"), &format!("$x{bits}"));
    }
    for name in VECTOR {
        body += &format!("(local.set $v ({name} (local.get $v) (local.get $w)))\n");
    }
    memory(&mut body, "v128", "$v");
    body += "
        (local.set $w (i32x4.splat (local.get $a32)))
        (local.set $w (i32x4.replace_lane 2 (local.get $w) (local.get $c)))
        (local.set $w (i8x16.shuffle 0 17 2 19 4 21 6 23 8 25 10 27 12 29 14 31 (local.get $v) (local.get $w)))
        (local.set $w (v128.bitselect (local.get $v) (local.get $w) (v128.not (local.get $v))))
        (local.set $c (i8x16.bitmask (local.get $w)))
        (local.set $a32 (i32x4.extract_lane 1 (local.get $w)))
        (local.set $w (i16x8.shl (local.get $w) (i32.const 3)))
        (local.set $w (f32x4.sqrt (local.get $w)))
        (local.set $a64 (i64.extend_i32_u (local.get $a32)))
        (local.set $a32 (i32.wrap_i64 (local.get $a64)))
        (local.set $x64 (f64.promote_f32 (local.get $x32)))
        (local.set $x32 (f32.demote_f64 (local.get $x64)))
        (local.set $x64 (f64.reinterpret_i64 (i64.reinterpret_f64 (local.get $x64))))
        (local.set $x32 (f32.reinterpret_i32 (i32.reinterpret_f32 (local.get $x32))))
        (memory.copy (i32.const 512) (i32.const 256) (i32.const 32))
        (memory.fill (i32.const 512) (i32.const 0) (i32.const 32))
        (local.set $a32 (i32.add (local.get $a32) (memory.size)))
        (local.set $a32 (call $own (local.get $a32)))
        (local.set $a32 (call $host (local.get $a32)))
        (local.set $a32 (call_indirect (type $one) (local.get $a32) (i32.and (local.get $left) (i32.const 1))))
        (block $two (block $one (block $zero
            (br_table $zero $one $two (i32.and (local.get $left) (i32.const 3))))
            (local.set $c (i32.const 1))) (local.set $c (i32.const 2)))
    ";
    let mut globals = String::new();
    for (name, kind, zero) in [("$a32", "i32", "0"), ("$a64", "i64", "0"), ("$x32", "f32", "0"), ("$x64", "f64", "0"), ("$v", "v128", "i64x2 0 0")] {
        globals += &format!("(global {name}g (mut {kind}) ({kind}.const {zero}))\n");
    }
    format!(
        "(module
            (type $one (func (param i32) (result i32)))
            (import \"host\" \"one\" (func $host (type $one)))
            (memory 1)
            (table funcref (elem $own $host))
            {globals}
            (func $own (type $one) (i32.xor (local.get 0) (i32.const 9)))
            (func (export \"run\") (param $left i32) (result i32)
                (local $done i32) (local $c i32) (local $at i32) (local $a32 i32) (local $b32 i32) (local $a64 i64) (local $b64 i64)
                (local $x32 f32) (local $y32 f32) (local $x64 f64) (local $y64 f64) (local $v v128) (local $w v128)
                (local.set $at (i32.const 64))
                (loop $again
                    {body}
                    (local.set $done (i32.add (local.get $done) (i32.const 1)))
                    (br_if $again (local.tee $left (i32.sub (local.get $left) (i32.const 1)))))
                (local.get $done)))"
    )
}

#[test]
fn a_long_loop_of_every_kind_of_instruction_keeps_the_stack() -> Result<(), String> {
    let run = || -> Result<u32, String> {
        let engine = Engine::default();
        let module = Module::new(&engine, module()).map_err(|error| error.to_string())?;
        let mut store = Store::new(&engine, ());
        let mut linker = Linker::new(&engine);
        let host = Func::wrap(&mut store, |value: i32| value.wrapping_add(1));
        linker.define("host", "one", host).map_err(|error| error.to_string())?;
        let instance = linker.instantiate_and_start(&mut store, &module).map_err(|error| error.to_string())?;
        let run = instance.get_typed_func::<u32, u32>(&store, "run").map_err(|error| error.to_string())?;
        run.call(&mut store, ROUNDS).map_err(|error| error.to_string())
    };
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(run).map_err(|error| error.to_string())?;
    let done = thread.join().map_err(|_| "実行のスレッドが panic した".to_owned())??;
    if done == ROUNDS { Ok(()) } else { Err(format!("{done} 回で終わった")) }
}
