//! D3DCompile の旗と対象の名前を調べ、翻訳の全体を進める。

use sake_num::{Absent, OrAbsent as _};
use crate::Refusal;
use crate::reader::Cut;
use sake_shader::preprocess::{Naming, Outcome, State, Verdict, Warnings, defined, stopped};
use crate::lower::{Ask, Failed, Note, Stage, Target, lower};
use crate::check;

/// 最適化をしない (D3DCOMPILE_SKIP_OPTIMIZATION)。
pub(super) const PLAIN: u32 = 4;
/// 行列を横に置く (D3DCOMPILE_PACK_MATRIX_ROW_MAJOR)。
const ROW: u32 = 8;
/// 行列を縦に置く (D3DCOMPILE_PACK_MATRIX_COLUMN_MAJOR)。
const COLUMN: u32 = 16;
/// 厳しく読む (D3DCOMPILE_ENABLE_STRICTNESS)。
const STRICT: u32 = 0x800;
/// 古い書き方を読む (D3DCOMPILE_ENABLE_BACKWARDS_COMPATIBILITY)。
const COMPATIBLE: u32 = 0x1000;
/// 警告を誤りにする (D3DCOMPILE_WARNINGS_ARE_ERRORS)。
const HARSH: u32 = 0x4_0000;
/// 資源の重なりを許す (D3DCOMPILE_RESOURCES_MAY_ALIAS)。
const ALIAS: u32 = 0x8_0000;
/// 調べるための名前の旗の両方 (D3DCOMPILE_DEBUG_NAME_FOR_SOURCE と D3DCOMPILE_DEBUG_NAME_FOR_BINARY)。
const NAMES: u32 = 0xC0_0000;
/// 使えない旗。
const UNKNOWN: u32 = 0xDF01_01C0;
/// 答えの容器が、実機で確かめた形になる旗。
const KNOWN: u32 = 2 | ROW | COLUMN | COMPATIBLE | HARSH;
/// 資源の区画の旗に、いつもある印。
const MARK: u32 = 0x100;

/// S_OK。
const DONE: u32 = 0;
/// E_FAIL。
const FAILED: u32 = 0x8000_4005;
/// E_NOTIMPL。
const MISSING: u32 = 0x8000_4001;
/// 誤り X3536 の答え。
const DUPLICATED: u32 = 0x8001_0064;
/// D3DERR_INVALIDCALL。
const INVALID: u32 = 0x8876_086C;
/// 誤りを書いたが終わりまで読めた時の答え。
const RAISED: u32 = 0x8876_0B59;

/// 入口の関数の名前の書き方。
#[derive(Clone, Copy, Debug)]
pub enum Entry<'a> {
    /// 番地が NULL。
    Missing,
    /// 読めない番地。
    Unreadable,
    /// 書かれた名前。
    Named(&'a [u8]),
}

/// 効果の旗のうち、両方が立つと、誤りの無いソースの翻訳が [`ABORTED`] で終わるもの。他の旗は何も変えない。
const CLASH: u32 = 0x30;
/// 翻訳が内部の誤りで終わった時の文。
const ABORTED: &[u8] = b"internal error: compilation aborted unexpectedly\n";

/// 翻訳の指定。
#[derive(Clone, Copy, Debug)]
pub struct Order<'a> {
    /// 対象の名前。
    pub target: &'a [u8],
    /// 入口の関数の名前。
    pub entry: Entry<'a>,
    /// 旗。
    pub flags: u32,
    /// 効果の旗。
    pub effect: u32,
    /// 比べる相手の容器が壊れていれば、その答え。
    pub torn: Option<u32>,
    /// 誤りと警告の行の、ソースの名前の書き方。
    pub naming: Naming,
    /// マクロの名前と値。
    pub defines: &'a [(Vec<u8>, Vec<u8>)],
}

/// 答えの出ない訳。
#[derive(Clone, Debug)]
pub enum Halted {
    /// 実機で確かめていない形。
    Refused(Refusal),
    /// 入口の関数の名前が要るのに、読めない。
    Entry,
}

/// 前処理の断りを、翻訳の断りにする。
///
/// # 契約
/// - 後: 前処理の断り @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 断りはどれでも
#[flux_rs::spec(fn(sake_shader::preprocess::Refusal) -> Halted)]
const fn refused(case: sake_shader::preprocess::Refusal) -> Halted {
    Halted::Refused(Refusal::Preprocess(case))
}

/// 対象の名前の種類。
enum Aim {
    /// 翻訳できる対象。
    Known(Target),
    /// 関数の集まり。
    Library,
    /// 新しい API で使えない、`ps_1_x`。
    Ancient,
    /// 名前は正しいが、答えを確かめていない対象。
    Other,
    /// 知らない名前。
    Wrong,
}

/// 名前 `name` の対象。
///
/// # 契約
/// - 後: 名前 `name` の対象 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> Aim)]
fn aim(name: &[u8]) -> Aim {
    let known = |stage, major, minor| Aim::Known(Target { stage, major, minor });
    match name {
        b"ps_4_0" => known(Stage::Pixel, 4, 0),
        b"ps_4_1" => known(Stage::Pixel, 4, 1),
        b"ps_5_0" => known(Stage::Pixel, 5, 0),
        b"vs_4_0" => known(Stage::Vertex, 4, 0),
        b"vs_4_1" => known(Stage::Vertex, 4, 1),
        b"vs_5_0" => known(Stage::Vertex, 5, 0),
        b"lib_4_0" | b"lib_4_1" | b"lib_5_0" | b"lib_4_0_level_9_1" | b"lib_4_0_level_9_3" => Aim::Library,
        b"ps_1_0" | b"ps_1_1" | b"ps_1_2" | b"ps_1_3" | b"ps_1_4" => Aim::Ancient,
        b"ps_2_0" | b"ps_2_a" | b"ps_2_b" | b"ps_2_sw" | b"ps_3_0" | b"ps_3_sw" | b"ps_4_0_level_9_1" | b"ps_4_0_level_9_3" | b"ps_5_1" | b"vs_1_0"
        | b"vs_1_1" | b"vs_2_0" | b"vs_2_a" | b"vs_2_sw" | b"vs_3_0" | b"vs_3_sw" | b"vs_4_0_level_9_1" | b"vs_4_0_level_9_3" | b"vs_5_1"
        | b"gs_4_0" | b"gs_4_1" | b"gs_5_0" | b"gs_5_1" | b"hs_5_0" | b"hs_5_1" | b"ds_5_0" | b"ds_5_1" | b"cs_4_0" | b"cs_4_1" | b"cs_5_0"
        | b"cs_5_1" | b"fx_2_0" | b"fx_4_0" | b"fx_4_1" | b"fx_5_0" | b"tx_1_0" => Aim::Other,
        _ => Aim::Wrong,
    }
}

/// 対象 `target` が関数の集まりか。
///
/// # 契約
/// - 後: 対象 `target` が関数の集まりなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> bool)]
#[must_use]
pub fn is_library(target: &[u8]) -> bool {
    matches!(aim(target), Aim::Library)
}

/// 旗と対象の名前だけで決まる答え。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 旗と対象の名前だけで決まる答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Order, &Aim) -> Option<(u32, Vec<u8>)>)]
fn early(order: &Order<'_>, aim: &Aim) -> Option<(u32, Vec<u8>)> {
    let has = |bits: u32| order.flags & bits == bits;
    if order.flags & UNKNOWN != 0 {
        return Some((INVALID, b"D3DCompile: Invalid flags specified\n".to_vec()));
    }
    if has(NAMES) {
        return Some((INVALID, b"D3DCompile: cannot specify source and binary debug names\n".to_vec()));
    }
    if matches!(order.entry, Entry::Missing) {
        return Some((INVALID, b"D3DCompile: pEntrypoint pointer is invalid\n".to_vec()));
    }
    if has(STRICT | COMPATIBLE) {
        let text = b"error X3116: Flags specified both compatibility and strict mode. These are mutually exclusive\n";
        return Some((INVALID, text.to_vec()));
    }
    if has(ALIAS) {
        let text = b"error X3719: D3DCompile: resources_may_alias option is only valid for cs_5_0+ targets\n";
        return Some((INVALID, text.to_vec()));
    }
    match aim {
        Aim::Known(_) | Aim::Library | Aim::Other => None,
        Aim::Ancient => {
            let text = b"error X3539: ps_1_x is no longer supported; use /Gec in fxc to automatically upgrade to ps_2_0\n\
                        error X3539: Alternately, fxc's /LD option allows use of the old compiler DLL\n\n";
            Some((MISSING, text.to_vec()))
        }
        Aim::Wrong => Some((INVALID, [b"error X3506: unrecognized compiler target '", order.target, b"'\n"].concat())),
    }
}

/// 旗と対象の名前だけでは、翻訳を断らないか。
///
/// # 契約
/// - 後: [`early`] の答えが無ければ真 @test(sake::guests d3dcompargs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも
#[flux_rs::spec(fn(&Order) -> bool)]
#[must_use]
pub fn passes(order: &Order<'_>) -> bool {
    early(order, &aim(order.target)).is_none()
}

/// 誤り `note` の、関数の答え。
///
/// # 契約
/// - 後: 誤り `note` の、関数の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&Note) -> u32)]
fn blamed(note: &Note) -> u32 {
    match note.code {
        "X4532" => MISSING,
        "X3500" if note.text.contains("recursive") => MISSING,
        "X3536" => DUPLICATED,
        _ => FAILED,
    }
}

/// 誤りと警告 `notes` を `state` に書く。
///
/// # 契約
/// - 後: 誤りと警告 `notes` を `state` に書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: state
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&mut State, &[Note]) -> ())]
fn written(state: &mut State, notes: &[Note]) {
    for note in notes {
        let class = format!("{} {}", if note.wrong { "error" } else { "warning" }, note.code);
        match note.place {
            Some(place) => state.report(place, &class, &[note.text.as_bytes()]),
            None => state.errors.extend_from_slice(format!("{class}: {}\n", note.text).as_bytes()),
        }
    }
}

/// `state` のソースを、指定 `order` で翻訳する。
///
/// # 契約
/// - 拒む: 文法の誤りで読み続けられなければ `Err`
/// - 後: `state` のソースを、指定 `order` で翻訳する @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(State, Order) -> Result<Outcome, Halted>)]
pub fn compile(state: State, order: Order<'_>) -> Result<Outcome, Halted> {
    // 繰り返しを展開する下げは一回ごとに呼び出しが深くなるので、足りなければ別のスタックを確保して走る。
    stacker::maybe_grow(RED_ZONE, STACK, || translated(state, order))
}

/// 下げに残っているべきスタックのバイト数。
const RED_ZONE: usize = 32 << 20;
/// 足りない時に確保するスタックのバイト数。
const STACK: usize = 64 << 20;

/// [`compile`] の中身。
///
/// # 契約
/// - 拒む: [`compile`] の拒むもの
/// - 後: [`compile`] の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: ソースはどの値でも
#[flux_rs::spec(fn(State, Order) -> Result<Outcome, Halted>)]
fn translated(mut state: State, order: Order<'_>) -> Result<Outcome, Halted> {
    let aim = aim(order.target);
    if order.target.starts_with(b"fx_") && matches!(aim, Aim::Other) || order.target.starts_with(b"cs_5") && order.flags & ALIAS != 0 {
        return Err(Halted::Refused(Refusal::ShaderTarget));
    }
    if let Some((result, text)) = early(&order, &aim) {
        state.errors = text;
        return Ok(Outcome::new(Verdict::Made { result, code: None }, state));
    }
    if let Some(result) = order.torn {
        state.errors.extend_from_slice(ABORTED);
        return Ok(Outcome::new(Verdict::Made { result, code: None }, state));
    }
    let Aim::Known(target) = aim else { return Err(Halted::Refused(Refusal::ShaderTarget)) };
    if order.flags & !(KNOWN | PLAIN) != 0 {
        return Err(Halted::Refused(Refusal::ShaderFlags));
    }
    state.hollow = true;
    state.naming = order.naming;
    if order.flags & HARSH != 0 {
        state.warnings = Warnings::Strict;
    }
    match defined(&mut state, order.defines) {
        Ok(true) => {}
        Ok(false) => return Ok(Outcome::new(Verdict::Made { result: RAISED, code: None }, state)),
        Err(stop) => return Ok(Outcome::new(stopped(stop).map_err(refused)?, state)),
    }
    let (program, mut state) = check(state, &target.name(), order.flags & COMPATIBLE != 0);
    let program = match program {
        Ok(Some(program)) => program,
        Ok(None) => return Ok(Outcome::new(Verdict::Made { result: FAILED, code: None }, state)),
        Err(Cut::Stop(stop)) => return Ok(Outcome::new(stopped(stop).map_err(refused)?, state)),
        Err(Cut::Refused(case)) => return Err(Halted::Refused(case)),
    };
    if order.effect & CLASH == CLASH {
        state.errors.extend_from_slice(ABORTED);
        return Ok(Outcome::new(Verdict::Made { result: FAILED, code: None }, state));
    }
    let Entry::Named(entry) = order.entry else { return Err(Halted::Entry) };
    let (result, code) = match lower(&program, Ask { target, entry, row: order.flags & ROW != 0, flags: order.flags | MARK }) {
        Ok((code, notes)) => {
            written(&mut state, &notes);
            if state.wrong { (RAISED, None) } else { (DONE, Some(code)) }
        }
        Err(Failed::Wrong(notes)) => {
            let result = notes.iter().rev().find(|note| note.wrong).map(blamed).absent(Absent::NotFound, FAILED);
            written(&mut state, &notes);
            (result, None)
        }
        Err(Failed::Refused(case)) => return Err(Halted::Refused(case)),
    };
    Ok(Outcome::new(Verdict::Made { result, code }, state))
}
