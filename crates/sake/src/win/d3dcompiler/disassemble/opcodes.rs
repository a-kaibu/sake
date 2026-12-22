//! シェーダーの命令の表: 番号ごとの名前、引数の数、即値の書き方、書き先の精度に合わせて読む引数。

/// 即値の書き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Numbers {
    /// 小数。
    Float,
    /// 整数 (小さければ 10 進、他は 16 進)。
    Int,
    /// 値の形から、整数・小数・16 進を選ぶ。
    Guess,
}

/// 引数を持つ命令。
#[derive(Clone, Copy, Debug)]
pub(super) struct Plain {
    /// 引数の数。
    pub(super) operands: u32,
    /// 即値の書き方。
    pub(super) numbers: Numbers,
    /// 書き先の精度に直して読む引数 (最下位のビットが先頭の引数)。
    pub(super) converts: u32,
}

/// 一つの番号の命令。
#[derive(Clone, Copy, Debug)]
pub(super) struct Opcode {
    /// 名前。
    pub(super) name: &'static str,
    /// 引数を持つ命令ならその形。宣言と付録の資料なら `None`。
    pub(super) plain: Option<Plain>,
}

/// 引数を持つ命令 `name`。
///
/// # 契約
/// - 後: 渡されたとおりの命令
///
/// 篩型で絞らない: 表を書くためのもので、値はどれでも
#[flux_rs::spec(fn(&str, u32, Numbers, u32) -> Opcode)]
const fn op(name: &'static str, operands: u32, numbers: Numbers, converts: u32) -> Opcode {
    Opcode { name, plain: Some(Plain { operands, numbers, converts }) }
}

/// 宣言か付録の資料 `name`。
///
/// # 契約
/// - 後: 引数の形の無い命令
///
/// 篩型で絞らない: 表を書くためのもので、名前はどれでも
#[flux_rs::spec(fn(&str) -> Opcode)]
const fn dcl(name: &'static str) -> Opcode {
    Opcode { name, plain: None }
}

use Numbers::{Float, Guess, Int};

/// 番号の順の命令。
static OPCODES: [Opcode; 236] = [
    op("add", 3, Float, 0b110),
    op("and", 3, Int, 0b110),
    op("break", 0, Int, 0),
    op("breakc", 1, Int, 0),
    op("call", 1, Int, 0),
    op("callc", 2, Int, 0),
    op("case", 1, Int, 0),
    op("continue", 0, Int, 0),
    op("continuec", 1, Int, 0),
    op("cut", 0, Int, 0),
    op("default", 0, Int, 0),
    op("deriv_rtx", 2, Float, 0b10),
    op("deriv_rty", 2, Float, 0b10),
    op("discard", 1, Int, 0),
    op("div", 3, Float, 0b110),
    op("dp2", 3, Float, 0b110),
    op("dp3", 3, Float, 0b110),
    op("dp4", 3, Float, 0b110),
    op("else", 0, Int, 0),
    op("emit", 0, Int, 0),
    op("emit_then_cut", 0, Int, 0),
    op("endif", 0, Int, 0),
    op("endloop", 0, Int, 0),
    op("endswitch", 0, Int, 0),
    op("eq", 3, Float, 0),
    op("exp", 2, Float, 0b10),
    op("frc", 2, Float, 0b10),
    op("ftoi", 2, Float, 0),
    op("ftou", 2, Float, 0),
    op("ge", 3, Float, 0),
    op("iadd", 3, Int, 0b110),
    op("if", 1, Int, 0),
    op("ieq", 3, Int, 0),
    op("ige", 3, Int, 0),
    op("ilt", 3, Int, 0),
    op("imad", 4, Int, 0b1110),
    op("imax", 3, Int, 0b110),
    op("imin", 3, Int, 0b110),
    op("imul", 4, Int, 0b1100),
    op("ine", 3, Int, 0),
    op("ineg", 2, Int, 0b10),
    op("ishl", 3, Int, 0b10),
    op("ishr", 3, Int, 0b10),
    op("itof", 2, Int, 0),
    op("label", 1, Int, 0),
    op("ld", 3, Int, 0),
    op("ldms", 4, Int, 0),
    op("log", 2, Float, 0b10),
    op("loop", 0, Int, 0),
    op("lt", 3, Float, 0),
    op("mad", 4, Float, 0b1110),
    op("min", 3, Float, 0b110),
    op("max", 3, Float, 0b110),
    dcl("customdata"),
    op("mov", 2, Guess, 0b10),
    op("movc", 4, Guess, 0b1100),
    op("mul", 3, Float, 0b110),
    op("ne", 3, Float, 0),
    op("nop", 0, Int, 0),
    op("not", 2, Int, 0b10),
    op("or", 3, Int, 0b110),
    op("resinfo", 3, Int, 0),
    op("ret", 0, Int, 0),
    op("retc", 1, Int, 0),
    op("round_ne", 2, Float, 0b10),
    op("round_ni", 2, Float, 0b10),
    op("round_pi", 2, Float, 0b10),
    op("round_z", 2, Float, 0b10),
    op("rsq", 2, Float, 0b10),
    op("sample", 4, Float, 0),
    op("sample_c", 5, Float, 0),
    op("sample_c_lz", 5, Float, 0),
    op("sample_l", 5, Float, 0),
    op("sample_d", 6, Float, 0),
    op("sample_b", 5, Float, 0),
    op("sqrt", 2, Float, 0b10),
    op("switch", 1, Int, 0),
    op("sincos", 3, Float, 0b100),
    op("udiv", 4, Int, 0b1100),
    op("ult", 3, Int, 0),
    op("uge", 3, Int, 0),
    op("umul", 4, Int, 0b1100),
    op("umad", 4, Int, 0b1110),
    op("umax", 3, Int, 0b110),
    op("umin", 3, Int, 0b110),
    op("ushr", 3, Int, 0b10),
    op("utof", 2, Int, 0),
    op("xor", 3, Int, 0b110),
    dcl("dcl_resource"),
    dcl("dcl_constantbuffer"),
    dcl("dcl_sampler"),
    dcl("dcl_indexrange"),
    dcl("dcl_outputtopology"),
    dcl("dcl_inputprimitive"),
    dcl("dcl_maxout"),
    dcl("dcl_input"),
    dcl("dcl_input_sgv"),
    dcl("dcl_input_siv"),
    dcl("dcl_input_ps"),
    dcl("dcl_input_ps_sgv"),
    dcl("dcl_input_ps_siv"),
    dcl("dcl_output"),
    dcl("dcl_output_sgv"),
    dcl("dcl_output_siv"),
    dcl("dcl_temps"),
    dcl("dcl_indexableTemp"),
    dcl("dcl_globalFlags"),
    op("jmp", 0, Int, 0),
    op("lod", 4, Int, 0),
    op("gather4", 4, Float, 0),
    op("samplepos", 3, Int, 0),
    op("sampleinfo", 2, Int, 0),
    op("", 0, Int, 0),
    dcl("hs_decls"),
    op("hs_control_point_phase", 0, Int, 0),
    op("hs_fork_phase", 0, Int, 0),
    op("hs_join_phase", 0, Int, 0),
    op("emit_stream", 1, Int, 0),
    op("cut_stream", 1, Int, 0),
    op("emit_then_cut_stream", 1, Int, 0),
    op("fcall", 1, Int, 0),
    op("bufinfo", 2, Int, 0),
    op("deriv_rtx_coarse", 2, Int, 0b10),
    op("deriv_rtx_fine", 2, Int, 0b10),
    op("deriv_rty_coarse", 2, Int, 0b10),
    op("deriv_rty_fine", 2, Int, 0b10),
    op("gather4_c", 5, Float, 0),
    op("gather4_po", 5, Int, 0),
    op("gather4_po_c", 6, Int, 0),
    op("rcp", 2, Int, 0b10),
    op("f32tof16", 2, Float, 0),
    op("f16tof32", 2, Int, 0),
    op("uaddc", 4, Int, 0b1100),
    op("usubb", 4, Int, 0b1100),
    op("countbits", 2, Int, 0b10),
    op("firstbit_hi", 2, Int, 0b10),
    op("firstbit_lo", 2, Int, 0b10),
    op("firstbit_shi", 2, Int, 0b10),
    op("ubfe", 4, Int, 0b10),
    op("ibfe", 4, Int, 0b10),
    op("bfi", 5, Int, 0b10),
    op("bfrev", 2, Int, 0b10),
    op("swapc", 5, Guess, 0b10),
    dcl("dcl_stream"),
    dcl("dcl_function_body"),
    dcl("dcl_function_table"),
    dcl("dcl_interface"),
    dcl("dcl_input_control_point_count"),
    dcl("dcl_output_control_point_count"),
    dcl("dcl_tessellator_domain"),
    dcl("dcl_tessellator_partitioning"),
    dcl("dcl_tessellator_output_primitive"),
    dcl("dcl_hs_max_tessfactor"),
    dcl("dcl_hs_fork_phase_instance_count"),
    dcl("dcl_hs_join_phase_instance_count"),
    dcl("dcl_thread_group"),
    dcl("dcl_uav_typed"),
    dcl("dcl_uav_raw"),
    dcl("dcl_uav_structured"),
    dcl("dcl_tgsm_raw"),
    dcl("dcl_tgsm_structured"),
    dcl("dcl_resource_raw"),
    dcl("dcl_resource_structured"),
    op("ld_uav_typed", 3, Int, 0),
    op("store_uav_typed", 3, Guess, 0),
    op("ld_raw", 3, Int, 0),
    op("store_raw", 3, Guess, 0),
    op("ld_structured", 4, Int, 0),
    op("store_structured", 4, Guess, 0),
    op("atomic_and", 3, Int, 0),
    op("atomic_or", 3, Int, 0),
    op("atomic_xor", 3, Int, 0),
    op("atomic_cmp_store", 4, Int, 0),
    op("atomic_iadd", 3, Int, 0),
    op("atomic_imax", 3, Int, 0),
    op("atomic_imin", 3, Int, 0),
    op("atomic_umax", 3, Int, 0),
    op("atomic_umin", 3, Int, 0),
    op("imm_atomic_alloc", 2, Int, 0),
    op("imm_atomic_consume", 2, Int, 0),
    op("imm_atomic_iadd", 4, Int, 0),
    op("imm_atomic_and", 4, Int, 0),
    op("imm_atomic_or", 4, Int, 0),
    op("imm_atomic_xor", 4, Int, 0),
    op("imm_atomic_exch", 4, Int, 0),
    op("imm_atomic_cmp_exch", 5, Int, 0),
    op("imm_atomic_imax", 4, Int, 0),
    op("imm_atomic_imin", 4, Int, 0),
    op("imm_atomic_umax", 4, Int, 0),
    op("imm_atomic_umin", 4, Int, 0),
    op("sync", 0, Int, 0),
    op("dadd", 3, Float, 0b110),
    op("dmax", 3, Float, 0b110),
    op("dmin", 3, Float, 0b110),
    op("dmul", 3, Float, 0b110),
    op("deq", 3, Float, 0),
    op("dge", 3, Float, 0),
    op("dlt", 3, Float, 0),
    op("dne", 3, Float, 0),
    op("dmov", 2, Float, 0b10),
    op("dmovc", 4, Float, 0b1100),
    op("dtof", 2, Float, 0b10),
    op("ftod", 2, Float, 0),
    op("eval_snapped", 3, Int, 0b10),
    op("eval_sample_index", 3, Int, 0b10),
    op("eval_centroid", 2, Int, 0b10),
    dcl("dcl_gsinstances"),
    op("abort", 0, Int, 0),
    op("debug_break", 0, Int, 0),
    op("", 0, Int, 0),
    op("ddiv", 3, Float, 0b110),
    op("dfma", 4, Int, 0b1110),
    op("drcp", 2, Int, 0b10),
    op("msad", 4, Int, 0b1110),
    op("dtoi", 2, Int, 0),
    op("dtou", 2, Int, 0),
    op("itod", 2, Int, 0),
    op("utod", 2, Int, 0),
    op("", 0, Int, 0),
    op("gather4_s", 5, Float, 0),
    op("gather4_c_s", 6, Float, 0),
    op("gather4_po_s", 6, Int, 0),
    op("gather4_po_c_s", 7, Int, 0),
    op("ld_s", 4, Int, 0),
    op("ldms_s", 5, Int, 0),
    op("ld_uav_typed_s", 4, Int, 0),
    op("ld_raw_s", 4, Int, 0),
    op("ld_structured_s", 5, Int, 0),
    op("sample_l_s", 6, Float, 0),
    op("sample_c_lz_s", 6, Float, 0),
    op("sample_cl_s", 6, Float, 0),
    op("sample_b_cl_s", 7, Float, 0),
    op("sample_d_cl_s", 8, Float, 0),
    op("sample_c_cl_s", 7, Float, 0),
    op("check_access_fully_mapped", 2, Int, 0),
    op("", 0, Int, 0),
];

/// 番号 `opcode` の命令。
///
/// # 契約
/// - 拒む: 無い番号なら `None` (Windows は表の外を読む)
/// - 後: 番号の命令 @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (無い番号は拒む)
#[flux_rs::spec(fn(u32) -> Option<Opcode>)]
pub(super) fn opcode(number: u32) -> Option<Opcode> {
    OPCODES.get(usize::try_from(number).ok()?).copied()
}
