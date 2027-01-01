/* [`d3d9ps3.c`] の渡す、3.0 のピクセルシェーダーの命令の列。 */
/* 入力を色へ写す。 */
static const DWORD ps_basic[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 定数を色へ写す。 */
static const DWORD ps_const_only[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 を書かない。 */
static const DWORD ps_no_color[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令が無い。 */
static const DWORD ps_empty[] = {
    1, 0xFFFF0300u, /* 版 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 の一部だけを書く。 */
static const DWORD ps_color_partial[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x80030800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 を二度に分けて書く。 */
static const DWORD ps_color_pieces[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x80030800u, 0xA0E40000u, /* mov */
    3, 0x02000001u, 0x800C0800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC1 だけを書く。 */
static const DWORD ps_color1_only[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0801u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 から oC3。 */
static const DWORD ps_color_all[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov */
    3, 0x02000001u, 0x800F0801u, 0xA0E40000u, /* mov */
    3, 0x02000001u, 0x800F0802u, 0xA0E40000u, /* mov */
    3, 0x02000001u, 0x800F0803u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC4。 */
static const DWORD ps_color_range[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x02000001u, 0x800F0804u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oDepth。 */
static const DWORD ps_depth[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x02000001u, 0x900F0800u, 0xA0000000u, /* mov oDepth, c0.x */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oDepth.x。 */
static const DWORD ps_depth_x[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x02000001u, 0x90010800u, 0xA0000000u, /* mov oDepth.x, c0.x */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの成分でない元の oDepth。 */
static const DWORD ps_depth_mixed[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x02000001u, 0x900F0800u, 0xA0E40000u, /* mov oDepth, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add で oDepth を書く。 */
static const DWORD ps_depth_add[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x03000002u, 0x900F0800u, 0xA0000000u, 0xA0000001u, /* add oDepth, c0.x, c1.x */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add で oC0 を書く。 */
static const DWORD ps_out_add[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* add */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texld で oC0 を書く。 */
static const DWORD ps_out_texld[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0800u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _sat の oC0。 */
static const DWORD ps_out_sat[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x801F0800u, 0xA0E40000u, /* mov_sat oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _pp の oC0。 */
static const DWORD ps_out_pp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x802F0800u, 0xA0E40000u, /* mov_pp oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _pp の一時レジスタ。 */
static const DWORD ps_temp_pp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x802F0000u, 0xA0E40000u, /* mov_pp r0, c0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _centroid の一時レジスタ。 */
static const DWORD ps_temp_centroid[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x804F0000u, 0xA0E40000u, /* mov_centroid r0, c0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 を読む。 */
static const DWORD ps_oc_read[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x02000001u, 0x800F0000u, 0x80E40800u, /* mov r0, oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_color v0。 */
static const DWORD ps_dcl_color[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x8000000Au, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_texcoord_pp。 */
static const DWORD ps_dcl_texcoord_pp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x902F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_texcoord_centroid。 */
static const DWORD ps_dcl_texcoord_centroid[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x904F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_texcoord_sat。 */
static const DWORD ps_dcl_texcoord_sat[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x901F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_position の入力。 */
static const DWORD ps_dcl_position[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_blendweight の入力。 */
static const DWORD ps_dcl_blendweight[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000001u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_normal の入力。 */
static const DWORD ps_dcl_normal[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000003u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_psize の入力。 */
static const DWORD ps_dcl_psize[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000004u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_tangent の入力。 */
static const DWORD ps_dcl_tangent[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000006u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_positiont の入力。 */
static const DWORD ps_dcl_positiont[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000009u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_fog の入力。 */
static const DWORD ps_dcl_fog[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x8000000Bu, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_depth の入力。 */
static const DWORD ps_dcl_depth[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x8000000Cu, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_sample の入力。 */
static const DWORD ps_dcl_sample[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x8000000Du, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 使い道の番号 15。 */
static const DWORD ps_dcl_index15[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x800F0005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* v9。 */
static const DWORD ps_input_last[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0009u, /* dcl v9 */
    3, 0x02000001u, 0x800F0800u, 0x90E40009u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* v10。 */
static const DWORD ps_input_range[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F000Au, /* dcl v10 */
    3, 0x02000001u, 0x800F0800u, 0x90E4000Au, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言しない v1。 */
static const DWORD ps_input_undeclared[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言の外の成分。 */
static const DWORD ps_input_wider[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x90030000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言の中の成分。 */
static const DWORD ps_input_within[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x90030000u, /* dcl v0 */
    3, 0x02000001u, 0x80030800u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800C0800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの入力を二つの意味で分ける。 */
static const DWORD ps_input_split[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x90030000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80010005u, 0x900C0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 成分の重なる二度の宣言。 */
static const DWORD ps_input_overlap[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80010005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ意味の二つの入力。 */
static const DWORD ps_input_semantic_twice[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0001u, /* dcl v1 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二つの色の入力。 */
static const DWORD ps_input_two_colors[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x8000000Au, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x8001000Au, 0x900F0001u, /* dcl v1 */
    4, 0x03000002u, 0x800F0800u, 0x90E40000u, 0x90E40001u, /* op 0x02 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の後の dcl。 */
static const DWORD ps_dcl_late[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の後の def。 */
static const DWORD ps_def_late[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    6, 0x05000051u, 0xA00F0001u, 0x3F800000u, 0x00000000u, 0x00000000u, 0x3F800000u, /* def c1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* def c0。 */
static const DWORD ps_def_const[] = {
    1, 0xFFFF0300u, /* 版 */
    6, 0x05000051u, 0xA00F0000u, 0x3F800000u, 0x00000000u, 0x00000000u, 0x3F800000u, /* def c0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* def c223。 */
static const DWORD ps_def_last[] = {
    1, 0xFFFF0300u, /* 版 */
    6, 0x05000051u, 0xA00F00DFu, 0x3F800000u, 0x00000000u, 0x00000000u, 0x3F800000u, /* def c223 */
    3, 0x02000001u, 0x800F0800u, 0xA0E400DFu, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* def c224。 */
static const DWORD ps_def_range[] = {
    1, 0xFFFF0300u, /* 版 */
    6, 0x05000051u, 0xA00F00E0u, 0x3F800000u, 0x00000000u, 0x00000000u, 0x3F800000u, /* def c224 */
    3, 0x02000001u, 0x800F0800u, 0xA0E400E0u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* def の二度。 */
static const DWORD ps_def_twice[] = {
    1, 0xFFFF0300u, /* 版 */
    6, 0x05000051u, 0xA00F0000u, 0x3F800000u, 0x00000000u, 0x00000000u, 0x3F800000u, /* def c0 */
    6, 0x05000051u, 0xA00F0000u, 0x3F800000u, 0x00000000u, 0x00000000u, 0x3F800000u, /* def c0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* c223。 */
static const DWORD ps_const_last[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E400DFu, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* c224。 */
static const DWORD ps_const_range[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E400E0u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r31。 */
static const DWORD ps_temp_last[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F001Fu, 0xA0E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x80E4001Fu, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r32。 */
static const DWORD ps_temp_range[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0020u, 0xA0E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない一時レジスタを読む。 */
static const DWORD ps_unwritten_temp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0x80E40005u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vPos を読む。 */
static const DWORD ps_vpos[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x90031000u, /* dcl vPos.xy */
    3, 0x02000001u, 0x80030800u, 0x90E41000u, /* mov */
    3, 0x02000001u, 0x800C0800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 全ての成分の vPos の宣言。 */
static const DWORD ps_vpos_full[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1000u, /* dcl vPos.xyzw */
    3, 0x02000001u, 0x800F0800u, 0x90E41000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言の外の vPos の成分。 */
static const DWORD ps_vpos_wider[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x90031000u, /* dcl vPos.xy */
    3, 0x02000001u, 0x800F0800u, 0x90E41000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vPos.x だけの宣言。 */
static const DWORD ps_vpos_x[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x90011000u, /* dcl vPos.x */
    3, 0x02000001u, 0x800F0800u, 0x90001000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言しない vPos。 */
static const DWORD ps_vpos_undeclared[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0x90E41000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace を比べる。 */
static const DWORD ps_vface[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    5, 0x04000058u, 0x800F0800u, 0x90FF1001u, 0xA0E40000u, 0xA0E40001u, /* cmp oC0, vFace, c0, c1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace を mov で読む。 */
static const DWORD ps_vface_mov[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    3, 0x02000001u, 0x800F0800u, 0x90E41001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言しない vFace。 */
static const DWORD ps_vface_undeclared[] = {
    1, 0xFFFF0300u, /* 版 */
    5, 0x04000058u, 0x800F0800u, 0x90FF1001u, 0xA0E40000u, 0xA0E40001u, /* cmp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace の if_lt。 */
static const DWORD ps_vface_if[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    3, 0x02040029u, 0x90FF1001u, 0xA0000000u, /* if_lt vFace, c0.x */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_2d の texld。 */
static const DWORD ps_texld_2d[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_cube の texld。 */
static const DWORD ps_texld_cube[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_volume の texld。 */
static const DWORD ps_texld_volume[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 標本の二度の宣言。 */
static const DWORD ps_dcl_sampler_twice[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* s15。 */
static const DWORD ps_sampler_last[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F080Fu, /* dcl s15 */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E4080Fu, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* s16。 */
static const DWORD ps_sampler_range[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0810u, /* dcl s16 */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40810u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言しない標本。 */
static const DWORD ps_sampler_undeclared[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _pp の標本の宣言。 */
static const DWORD ps_sampler_pp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA02F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えた標本。 */
static const DWORD ps_texld_swizzled_sampler[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA01B0800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 定数の座標。 */
static const DWORD ps_texld_const[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0002u, 0xA0E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texld の一部の成分。 */
static const DWORD ps_texld_mask[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x80030002u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x800C0800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _sat の texld。 */
static const DWORD ps_texld_sat[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x801F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 符号を逆にした座標。 */
static const DWORD ps_texld_neg_coordinate[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0002u, 0x91E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えた座標。 */
static const DWORD ps_texld_swizzle_coordinate[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0002u, 0x901B0000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldp。 */
static const DWORD ps_texldp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03010042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x10042 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldb。 */
static const DWORD ps_texldb[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03020042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x20042 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldl。 */
static const DWORD ps_texldl[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x0300005Fu, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x5F */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldd。 */
static const DWORD ps_texldd[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0xA0E40000u, 0xA0E40001u, /* op 0x5D */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 標本した値で標本を重ねる。 */
static const DWORD ps_dependent[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x03000042u, 0x800F0000u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texkill r0。 */
static const DWORD ps_texkill[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000041u, 0x800F0000u, /* texkill r0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texkill v0。 */
static const DWORD ps_texkill_v[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    2, 0x01000041u, 0x900F0000u, /* texkill v0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texkill c0。 */
static const DWORD ps_texkill_c[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000041u, 0xA00F0000u, /* texkill c0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texkill の一部の成分。 */
static const DWORD ps_texkill_xy[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000041u, 0x80030000u, /* texkill r0.xy */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていないレジスタの texkill。 */
static const DWORD ps_texkill_unwritten[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000041u, 0x800F0003u, /* texkill r3 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsx。 */
static const DWORD ps_dsx[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200005Bu, 0x800F0002u, 0x80E40000u, /* dsx */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsx の定数の元。 */
static const DWORD ps_dsx_const[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200005Bu, 0x800F0002u, 0xA0E40000u, /* dsx */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsx の入力の元。 */
static const DWORD ps_dsx_input[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200005Bu, 0x800F0002u, 0x90E40000u, /* dsx */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsy。 */
static const DWORD ps_dsy[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200005Cu, 0x800F0002u, 0x80E40000u, /* dsy */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsy の定数の元。 */
static const DWORD ps_dsy_const[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200005Cu, 0x800F0002u, 0xA0E40000u, /* dsy */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsy の入力の元。 */
static const DWORD ps_dsy_input[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200005Cu, 0x800F0002u, 0x90E40000u, /* dsy */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mov の命令。 */
static const DWORD ps_op_mov[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mov で oC0 を書く。 */
static const DWORD ps_out_mov[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add の命令。 */
static const DWORD ps_op_add[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* add */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sub の命令。 */
static const DWORD ps_op_sub[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000003u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* sub */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sub で oC0 を書く。 */
static const DWORD ps_out_sub[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000003u, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* sub */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mad の命令。 */
static const DWORD ps_op_mad[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mad で oC0 を書く。 */
static const DWORD ps_out_mad[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x800F0800u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mul の命令。 */
static const DWORD ps_op_mul[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* mul */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mul で oC0 を書く。 */
static const DWORD ps_out_mul[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* mul */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp の命令。 */
static const DWORD ps_op_rcp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x800F0002u, 0x80000000u, /* rcp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp で oC0 を書く。 */
static const DWORD ps_out_rcp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x800F0800u, 0x80000000u, /* rcp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq の命令。 */
static const DWORD ps_op_rsq[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x800F0002u, 0x80000000u, /* rsq */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq で oC0 を書く。 */
static const DWORD ps_out_rsq[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x800F0800u, 0x80000000u, /* rsq */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp3 の命令。 */
static const DWORD ps_op_dp3[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dp3 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp3 で oC0 を書く。 */
static const DWORD ps_out_dp3[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* dp3 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp4 の命令。 */
static const DWORD ps_op_dp4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dp4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp4 で oC0 を書く。 */
static const DWORD ps_out_dp4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* dp4 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* min の命令。 */
static const DWORD ps_op_min[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* min */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* min で oC0 を書く。 */
static const DWORD ps_out_min[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* min */
    1, 0x0000FFFFu, /* end */
    0,
};
/* max の命令。 */
static const DWORD ps_op_max[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* max */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* max で oC0 を書く。 */
static const DWORD ps_out_max[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* max */
    1, 0x0000FFFFu, /* end */
    0,
};
/* slt の命令。 */
static const DWORD ps_op_slt[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* slt */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* slt で oC0 を書く。 */
static const DWORD ps_out_slt[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* slt */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sge の命令。 */
static const DWORD ps_op_sge[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* sge */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sge で oC0 を書く。 */
static const DWORD ps_out_sge[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* sge */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp の命令。 */
static const DWORD ps_op_exp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x800F0002u, 0x80000000u, /* exp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp で oC0 を書く。 */
static const DWORD ps_out_exp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x800F0800u, 0x80000000u, /* exp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* log の命令。 */
static const DWORD ps_op_log[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x800F0002u, 0x80000000u, /* log */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* log で oC0 を書く。 */
static const DWORD ps_out_log[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x800F0800u, 0x80000000u, /* log */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lit の命令。 */
static const DWORD ps_op_lit[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0x800F0002u, 0x80E40000u, /* lit */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lit で oC0 を書く。 */
static const DWORD ps_out_lit[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0x800F0800u, 0x80E40000u, /* lit */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dst の命令。 */
static const DWORD ps_op_dst[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dst */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dst で oC0 を書く。 */
static const DWORD ps_out_dst[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* dst */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の命令。 */
static const DWORD ps_op_lrp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp で oC0 を書く。 */
static const DWORD ps_out_lrp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x800F0800u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* frc の命令。 */
static const DWORD ps_op_frc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x800F0002u, 0x80E40000u, /* frc */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* frc で oC0 を書く。 */
static const DWORD ps_out_frc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x800F0800u, 0x80E40000u, /* frc */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x4 の命令。 */
static const DWORD ps_op_m4x4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0x800F0002u, 0x80E40000u, 0xA0E40000u, /* m4x4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x4 で oC0 を書く。 */
static const DWORD ps_out_m4x4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0x800F0800u, 0x80E40000u, 0xA0E40000u, /* m4x4 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x3 の命令。 */
static const DWORD ps_op_m4x3[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000015u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* m4x3 */
    3, 0x02000001u, 0x80070800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x3 で oC0 を書く。 */
static const DWORD ps_out_m4x3[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000015u, 0x80070800u, 0x80E40000u, 0xA0E40000u, /* m4x3 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x4 の命令。 */
static const DWORD ps_op_m3x4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000016u, 0x800F0002u, 0x80E40000u, 0xA0E40000u, /* m3x4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x4 で oC0 を書く。 */
static const DWORD ps_out_m3x4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000016u, 0x800F0800u, 0x80E40000u, 0xA0E40000u, /* m3x4 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x3 の命令。 */
static const DWORD ps_op_m3x3[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000017u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* m3x3 */
    3, 0x02000001u, 0x80070800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x3 で oC0 を書く。 */
static const DWORD ps_out_m3x3[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000017u, 0x80070800u, 0x80E40000u, 0xA0E40000u, /* m3x3 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x2 の命令。 */
static const DWORD ps_op_m3x2[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000018u, 0x80030002u, 0x80E40000u, 0xA0E40000u, /* m3x2 */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x2 で oC0 を書く。 */
static const DWORD ps_out_m3x2[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000018u, 0x80030800u, 0x80E40000u, 0xA0E40000u, /* m3x2 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の命令。 */
static const DWORD ps_op_pow[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0002u, 0x80000000u, 0x80000001u, /* pow */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow で oC0 を書く。 */
static const DWORD ps_out_pow[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0800u, 0x80000000u, 0x80000001u, /* pow */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs の命令。 */
static const DWORD ps_op_crs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80070002u, 0x80E40000u, 0x80E40001u, /* crs */
    3, 0x02000001u, 0x80070800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs で oC0 を書く。 */
static const DWORD ps_out_crs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80070800u, 0x80E40000u, 0x80E40001u, /* crs */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sgn の命令。 */
static const DWORD ps_op_sgn[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0x800F0002u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sgn で oC0 を書く。 */
static const DWORD ps_out_sgn[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0x800F0800u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    1, 0x0000FFFFu, /* end */
    0,
};
/* abs の命令。 */
static const DWORD ps_op_abs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0x800F0002u, 0x80E40000u, /* abs */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* abs で oC0 を書く。 */
static const DWORD ps_out_abs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0x800F0800u, 0x80E40000u, /* abs */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm の命令。 */
static const DWORD ps_op_nrm[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x800F0002u, 0x80E40000u, /* nrm */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm で oC0 を書く。 */
static const DWORD ps_out_nrm[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x800F0800u, 0x80E40000u, /* nrm */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sincos の命令。 */
static const DWORD ps_op_sincos[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000025u, 0x80030002u, 0x80000000u, /* sincos */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sincos で oC0 を書く。 */
static const DWORD ps_out_sincos[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000025u, 0x80030800u, 0x80000000u, /* sincos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mova の命令。 */
static const DWORD ps_op_mova[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200002Eu, 0x800F0002u, 0x80E40000u, /* mova */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mova で oC0 を書く。 */
static const DWORD ps_out_mova[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200002Eu, 0x800F0800u, 0x80E40000u, /* mova */
    1, 0x0000FFFFu, /* end */
    0,
};
/* expp の命令。 */
static const DWORD ps_op_expp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0x800F0002u, 0x80000000u, /* expp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* expp で oC0 を書く。 */
static const DWORD ps_out_expp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0x800F0800u, 0x80000000u, /* expp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* logp の命令。 */
static const DWORD ps_op_logp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0x800F0002u, 0x80000000u, /* logp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* logp で oC0 を書く。 */
static const DWORD ps_out_logp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0x800F0800u, 0x80000000u, /* logp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* cnd の命令。 */
static const DWORD ps_op_cnd[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000050u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* cnd */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* cnd で oC0 を書く。 */
static const DWORD ps_out_cnd[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000050u, 0x800F0800u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* cnd */
    1, 0x0000FFFFu, /* end */
    0,
};
/* cmp の命令。 */
static const DWORD ps_op_cmp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000058u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* cmp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* cmp で oC0 を書く。 */
static const DWORD ps_out_cmp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000058u, 0x800F0800u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* cmp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp2add の命令。 */
static const DWORD ps_op_dp2add[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x0400005Au, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0x80000000u, /* dp2add */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp2add で oC0 を書く。 */
static const DWORD ps_out_dp2add[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x0400005Au, 0x800F0800u, 0x80E40000u, 0x80E40001u, 0x80000000u, /* dp2add */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp2add の三つ目の元が一つの成分でない。 */
static const DWORD ps_dp2add_mixed[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x0400005Au, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* op 0x5A */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二つの定数を読む。 */
static const DWORD ps_two_constants[] = {
    1, 0xFFFF0300u, /* 版 */
    4, 0x03000002u, 0x800F0002u, 0xA0E40000u, 0xA0E40001u, /* op 0x02 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二つの入力を読む。 */
static const DWORD ps_two_inputs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x8000000Au, 0x900F0001u, /* dcl v1 */
    4, 0x03000002u, 0x800F0002u, 0x90E40000u, 0x90E40001u, /* op 0x02 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入力と vPos を読む。 */
static const DWORD ps_input_and_vpos[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0x90031000u, /* dcl vPos.xy */
    4, 0x03000002u, 0x80030002u, 0x90E40000u, 0x90E41000u, /* op 0x02 */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x800C0800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp の元が一つの成分でない。 */
static const DWORD ps_scalar_rcp_mixed[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x800F0002u, 0x80E40000u, /* op 0x06 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq の元が一つの成分でない。 */
static const DWORD ps_scalar_rsq_mixed[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x800F0002u, 0x80E40000u, /* op 0x07 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp の元が一つの成分でない。 */
static const DWORD ps_scalar_exp_mixed[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x800F0002u, 0x80E40000u, /* op 0x0E */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* log の元が一つの成分でない。 */
static const DWORD ps_scalar_log_mixed[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x800F0002u, 0x80E40000u, /* op 0x0F */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の二つ目の元が一つの成分でない。 */
static const DWORD ps_scalar_pow_mixed[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0002u, 0x80000000u, 0x80E40001u, /* op 0x20 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm を xy へ書く。 */
static const DWORD ps_nrm_mask[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x80030002u, 0x80E40000u, /* op 0x24 */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x800C0800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sincos を xyz へ書く。 */
static const DWORD ps_sincos_mask[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000025u, 0x80070002u, 0x80000000u, /* op 0x25 */
    3, 0x02000001u, 0x80070800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x80080800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の書く先が指数の元。 */
static const DWORD ps_pow_same_exponent[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0001u, 0x80000000u, 0x80000001u, /* op 0x20 */
    3, 0x02000001u, 0x800F0800u, 0x80E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs の書く先が元。 */
static const DWORD ps_crs_same[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80070000u, 0x80E40000u, 0x80E40001u, /* op 0x21 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x4 の書く先が元。 */
static const DWORD ps_m4x4_same[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0x800F0000u, 0x80E40000u, 0xA0E40000u, /* op 0x14 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の書く先が一つ目の元。 */
static const DWORD ps_lrp_same[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x800F0000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* op 0x12 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm の書く先が元。 */
static const DWORD ps_nrm_same[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x800F0000u, 0x80E40000u, /* op 0x24 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sincos の書く先が元。 */
static const DWORD ps_sincos_same[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000025u, 0x80030000u, 0x80000000u, /* op 0x25 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 絶対値の元。 */
static const DWORD ps_source_abs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x8BE40000u, /* mov r2, r0_abs */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 符号を逆にした絶対値の元。 */
static const DWORD ps_source_negabs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x8CE40000u, /* mov r2, -r0_abs */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _sat の一時レジスタ。 */
static const DWORD ps_saturate[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x801F0002u, 0x80E40000u, /* mov_sat r2, r0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入力の aL の相対の番地。 */
static const DWORD ps_relative_input[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000001u, 0x800F0002u, 0x90E42000u, 0xF0E40800u, /* mov r2, v[aL] */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の外の v[aL]。 */
static const DWORD ps_relative_input_outside[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    4, 0x03000001u, 0x800F0002u, 0x90E42000u, 0xF0E40800u, /* mov r2, v[aL] */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 定数の aL の相対の番地。 */
static const DWORD ps_relative_const[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000001u, 0x800F0002u, 0xA0E42000u, 0xF0E40800u, /* mov r2, c[aL] */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* aL を読む。 */
static const DWORD ps_al_source[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0x800F0002u, 0xF0E40800u, /* mov r2, aL */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp と条件付きの mov。 */
static const DWORD ps_setp[] = {
    1, 0xFFFF0300u, /* 版 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40000u, 0xA0E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x13000001u, 0x800F0800u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* !p0.x の条件。 */
static const DWORD ps_setp_not[] = {
    1, 0xFFFF0300u, /* 版 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40000u, 0xA0E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x13000001u, 0x800F0800u, 0xBD001000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない p0 の条件。 */
static const DWORD ps_pred_unwritten[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x13000001u, 0x800F0800u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp は二つの定数を読む。 */
static const DWORD ps_setp_two_constants[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40002u, 0xA0E40003u, /* setp p0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_gt。 */
static const DWORD ps_setp_t_gt[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x13000001u, 0x800F0800u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt。 */
static const DWORD ps_ifc_t_gt[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_eq。 */
static const DWORD ps_setp_t_eq[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0302005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x13000001u, 0x800F0800u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_eq。 */
static const DWORD ps_ifc_t_eq[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02020029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_ge。 */
static const DWORD ps_setp_t_ge[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0303005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x13000001u, 0x800F0800u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_ge。 */
static const DWORD ps_ifc_t_ge[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02030029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_lt。 */
static const DWORD ps_setp_t_lt[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0304005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x13000001u, 0x800F0800u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_lt。 */
static const DWORD ps_ifc_t_lt[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02040029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_ne。 */
static const DWORD ps_setp_t_ne[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0305005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x13000001u, 0x800F0800u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_ne。 */
static const DWORD ps_ifc_t_ne[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02050029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_le。 */
static const DWORD ps_setp_t_le[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0306005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x13000001u, 0x800F0800u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_le。 */
static const DWORD ps_ifc_t_le[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02060029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if b0。 */
static const DWORD ps_if_bool[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if p0.x。 */
static const DWORD ps_if_pred[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0001000u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if !p0.w。 */
static const DWORD ps_if_notpred[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xBDFF1000u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えの無い if p0。 */
static const DWORD ps_if_pred_full[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0E41000u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの成分でない元の if_gt。 */
static const DWORD ps_ifc_mixed[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80E40000u, 0x80E40001u, /* if_cmp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の break。 */
static const DWORD ps_break_rep[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の break_gt。 */
static const DWORD ps_break_loop[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0201002Du, 0x80000000u, 0x80000001u, /* break_cmp */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* breakp p0.x。 */
static const DWORD ps_break_pred[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000060u, 0xB0001000u, /* breakp */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えの無い breakp。 */
static const DWORD ps_breakp_full[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000060u, 0xB0E41000u, /* breakp */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 繰り返しの外の break。 */
static const DWORD ps_break_outside[] = {
    1, 0xFFFF0300u, /* 版 */
    1, 0x0000002Cu, /* break */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 繰り返しの外の break_gt。 */
static const DWORD ps_breakc_outside[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0201002Du, 0x80000000u, 0x80000001u, /* break_cmp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の loop。 */
static const DWORD ps_loop_depth4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の rep。 */
static const DWORD ps_rep_depth4[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の呼び出し。 */
static const DWORD ps_call_depth4[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41001u, /* label l1 */
    2, 0x01000019u, 0xA0E41002u, /* call l2 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41002u, /* label l2 */
    2, 0x01000019u, 0xA0E41003u, /* call l3 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41003u, /* label l3 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 5 段の loop。 */
static const DWORD ps_loop_depth5[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 5 段の rep。 */
static const DWORD ps_rep_depth5[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 5 段の呼び出し。 */
static const DWORD ps_call_depth5[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41001u, /* label l1 */
    2, 0x01000019u, 0xA0E41002u, /* call l2 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41002u, /* label l2 */
    2, 0x01000019u, 0xA0E41003u, /* call l3 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41003u, /* label l3 */
    2, 0x01000019u, 0xA0E41004u, /* call l4 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41004u, /* label l4 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 24 段の if。 */
static const DWORD ps_if_depth24[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 24 段の if_gt。 */
static const DWORD ps_ifc_depth24[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 25 段の if。 */
static const DWORD ps_if_depth25[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 25 段の if_gt。 */
static const DWORD ps_ifc_depth25[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼び出し。 */
static const DWORD ps_call_basic[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz b0。 */
static const DWORD ps_callnz_bool[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40800u, /* callnz l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz p0.x。 */
static const DWORD ps_callnz_pred[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x0200001Au, 0xA0E41000u, 0xB0001000u, /* callnz l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l2047。 */
static const DWORD ps_label_2047[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000019u, 0xA0E417FFu, /* call l2047 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E417FFu, /* label l2047 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l2048。 */
static const DWORD ps_label_2048[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000019u, 0xA0E41800u, /* call l2048 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41800u, /* label l2048 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中の ret。 */
static const DWORD ps_ret_in_if[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000001Cu, /* ret */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の後の命令。 */
static const DWORD ps_after_ret[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret だけ。 */
static const DWORD ps_ret_alone[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の後でない label。 */
static const DWORD ps_label_no_ret_before[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼ばない label。 */
static const DWORD ps_label_unused[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い label の呼び出し。 */
static const DWORD ps_call_undefined[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の無い呼び出し先。 */
static const DWORD ps_label_no_ret[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 後ろ向きの呼び出し。 */
static const DWORD ps_call_backward[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の外の c[aL]。 */
static const DWORD ps_al_outside[] = {
    1, 0xFFFF0300u, /* 版 */
    4, 0x03000001u, 0x800F0002u, 0xA0E42000u, 0xF0E40800u, /* mov r2, c[aL] */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 閉じない loop。 */
static const DWORD ps_loop_unclosed[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 閉じない if。 */
static const DWORD ps_if_unclosed[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の無い endloop。 */
static const DWORD ps_endloop_alone[] = {
    1, 0xFFFF0300u, /* 版 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い else。 */
static const DWORD ps_else_alone[] = {
    1, 0xFFFF0300u, /* 版 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い endif。 */
static const DWORD ps_endif_alone[] = {
    1, 0xFFFF0300u, /* 版 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* i16。 */
static const DWORD ps_rep_range[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000026u, 0xF0E40010u, /* rep i16 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep を endloop で閉じる。 */
static const DWORD ps_rep_endloop[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop を endrep で閉じる。 */
static const DWORD ps_loop_endrep[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* defi と defb。 */
static const DWORD ps_defs[] = {
    1, 0xFFFF0300u, /* 版 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000001u, 0x00000000u, /* defi i0 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000001u, /* defb b0 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の texld。 */
static const DWORD ps_texld_in_loop[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texld。 */
static const DWORD ps_texld_in_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の dsx。 */
static const DWORD ps_dsx_in_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    3, 0x0200005Bu, 0x800F0002u, 0x80E40000u, /* dsx */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中の texkill。 */
static const DWORD ps_texkill_in_if[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000041u, 0x800F0000u, /* texkill r0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中だけで oC0 を書く。 */
static const DWORD ps_output_in_if[] = {
    1, 0xFFFF0300u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mov。 */
static const DWORD ps_p_mov[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000001u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの add。 */
static const DWORD ps_p_add[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000002u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) add */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sub。 */
static const DWORD ps_p_sub[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000003u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) sub */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mad。 */
static const DWORD ps_p_mad[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000004u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) mad */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mul。 */
static const DWORD ps_p_mul[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000005u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) mul */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの rcp。 */
static const DWORD ps_p_rcp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000006u, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) rcp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの rsq。 */
static const DWORD ps_p_rsq[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000007u, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) rsq */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp3。 */
static const DWORD ps_p_dp3[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000008u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dp3 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp4。 */
static const DWORD ps_p_dp4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000009u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dp4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの min。 */
static const DWORD ps_p_min[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Au, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) min */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの max。 */
static const DWORD ps_p_max[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Bu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) max */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの slt。 */
static const DWORD ps_p_slt[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Cu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) slt */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sge。 */
static const DWORD ps_p_sge[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Du, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) sge */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの exp。 */
static const DWORD ps_p_exp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300000Eu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) exp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの log。 */
static const DWORD ps_p_log[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300000Fu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) log */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの lit。 */
static const DWORD ps_p_lit[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000010u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) lit */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dst。 */
static const DWORD ps_p_dst[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000011u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dst */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの lrp。 */
static const DWORD ps_p_lrp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000012u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) lrp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの frc。 */
static const DWORD ps_p_frc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000013u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) frc */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m4x4。 */
static const DWORD ps_p_m4x4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000014u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m4x4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m4x3。 */
static const DWORD ps_p_m4x3[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000015u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m4x3 */
    3, 0x02000001u, 0x80070800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m3x4。 */
static const DWORD ps_p_m3x4[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000016u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m3x4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m3x3。 */
static const DWORD ps_p_m3x3[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000017u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m3x3 */
    3, 0x02000001u, 0x80070800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m3x2。 */
static const DWORD ps_p_m3x2[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000018u, 0x80030002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m3x2 */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの pow。 */
static const DWORD ps_p_pow[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000020u, 0x800F0002u, 0xB0E41000u, 0x80000000u, 0x80000001u, /* (p0) pow */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの crs。 */
static const DWORD ps_p_crs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000021u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) crs */
    3, 0x02000001u, 0x80070800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sgn。 */
static const DWORD ps_p_sgn[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000022u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* (p0) sgn */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの abs。 */
static const DWORD ps_p_abs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000023u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) abs */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの nrm。 */
static const DWORD ps_p_nrm[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000024u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) nrm */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sincos。 */
static const DWORD ps_p_sincos[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000025u, 0x80030002u, 0xB0E41000u, 0x80000000u, /* (p0) sincos */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの expp。 */
static const DWORD ps_p_expp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300004Eu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) expp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの logp。 */
static const DWORD ps_p_logp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300004Fu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) logp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの cnd。 */
static const DWORD ps_p_cnd[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000050u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) cnd */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの cmp。 */
static const DWORD ps_p_cmp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000058u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) cmp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp2add。 */
static const DWORD ps_p_dp2add[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x1500005Au, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0x80000000u, /* (p0) dp2add */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの texld。 */
static const DWORD ps_p_texld[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000042u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40800u, /* (p0) texld */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの texldl。 */
static const DWORD ps_p_texldl[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400005Fu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40800u, /* (p0) texldl */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの texkill。 */
static const DWORD ps_p_texkill[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x12000041u, 0x800F0000u, 0xB0E41000u, /* (p0) texkill */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dsx。 */
static const DWORD ps_p_dsx[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300005Bu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) dsx */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace を cmp の条件にする。 */
static const DWORD ps_vface_cmp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000058u, 0x800F0002u, 0x90E41001u, 0x80E40000u, 0x80E40001u, /* op 0x58 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 符号を逆にした vFace の cmp。 */
static const DWORD ps_vface_cmp_neg[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000058u, 0x800F0002u, 0x91E41001u, 0x80E40000u, 0x80E40001u, /* op 0x58 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace を cmp の二つ目の元にする。 */
static const DWORD ps_vface_cmp_second[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000058u, 0x800F0002u, 0x80E40000u, 0x90E41001u, 0x80E40001u, /* op 0x58 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace の if_lt。 */
static const DWORD ps_vface_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    3, 0x02040029u, 0x90E41001u, 0xA0000000u, /* if_lt vFace, c0.x */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace の break_lt。 */
static const DWORD ps_vface_breakc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0204002Du, 0x90E41001u, 0xA0000000u, /* break_cmp */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace の setp。 */
static const DWORD ps_vface_setp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    4, 0x0304005Eu, 0xB00F1000u, 0x90E41001u, 0xA0E40000u, /* setp_lt p0, vFace, c0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace を add で読む。 */
static const DWORD ps_vface_add[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0002u, 0x90E41001u, 0x80E40000u, /* op 0x02 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace を x で宣言する。 */
static const DWORD ps_vface_dcl_x[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x90011001u, /* dcl vFace.x */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000058u, 0x800F0002u, 0x90E41001u, 0x80E40000u, 0x80E40001u, /* op 0x58 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_position1 の入力。 */
static const DWORD ps_dcl_position1[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80010000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dcl_color2 の入力。 */
static const DWORD ps_dcl_color2[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x8002000Au, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vPos と定数。 */
static const DWORD ps_vpos_in_add[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x90031000u, /* dcl vPos.xy */
    4, 0x03000002u, 0x80030002u, 0x90E41000u, 0xA0E40000u, /* op 0x02 */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x800C0800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r# の勾配の texldd。 */
static const DWORD ps_texldd_temps[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0x80E40000u, 0x80E40001u, /* op 0x5D */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ入力の texldd。 */
static const DWORD ps_texldd_inputs[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    6, 0x0500005Du, 0x800F0002u, 0x90E40000u, 0xA0E40800u, 0x90E40000u, 0x90E40000u, /* op 0x5D */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texld で oDepth を書く。 */
static const DWORD ps_depth_texld[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x03000042u, 0x900F0800u, 0x90E40000u, 0xA0E40800u, /* texld oDepth */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oDepth を二度書く。 */
static const DWORD ps_depth_twice[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x02000001u, 0x900F0800u, 0xA0000000u, /* mov */
    3, 0x02000001u, 0x900F0800u, 0xA0000001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oDepth を読む。 */
static const DWORD ps_depth_read[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40800u, /* mov r0, oDepth */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 の一部への add。 */
static const DWORD ps_oc_sincos_mask[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    4, 0x03000002u, 0x80010801u, 0xA0E40000u, 0xA0E40000u, /* op 0x02 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 静的な if の中の r# の texld。 */
static const DWORD ps_dyn_texld_static_if[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の r# の texld。 */
static const DWORD ps_dyn_texld_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の else の中の r# の texld。 */
static const DWORD ps_dyn_texld_ifc_else[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    1, 0x0000002Au, /* else */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の後の r# の texld。 */
static const DWORD ps_dyn_texld_after_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の if b0 の中。 */
static const DWORD ps_dyn_texld_static_in_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    2, 0x01000028u, 0xE0E40800u, /* if */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if p0.x の中の r# の texld。 */
static const DWORD ps_dyn_texld_ifp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0001000u, /* if */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texldb。 */
static const DWORD ps_dyn_texldb_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    4, 0x03020042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x20042 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texldp。 */
static const DWORD ps_dyn_texldp_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    4, 0x03010042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x10042 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texldl。 */
static const DWORD ps_dyn_texldl_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    4, 0x0300005Fu, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x5F */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texldd。 */
static const DWORD ps_dyn_texldd_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    6, 0x0500005Du, 0x800F0002u, 0x80E40000u, 0xA0E40800u, 0x80E40000u, 0x80E40001u, /* op 0x5D */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の定数の texld。 */
static const DWORD ps_dyn_texld_const_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    4, 0x03000042u, 0x800F0002u, 0xA0E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の r# の dsy。 */
static const DWORD ps_dyn_dsy_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    3, 0x0200005Cu, 0x800F0002u, 0x80E40000u, /* dsy */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の v# の dsx。 */
static const DWORD ps_dyn_dsx_input_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    3, 0x0200005Bu, 0x800F0002u, 0x90E40000u, /* dsx v0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texkill。 */
static const DWORD ps_dyn_texkill_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    2, 0x01000041u, 0x800F0000u, /* texkill r0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break の無い rep の中。 */
static const DWORD ps_dyn_texld_rep[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break の前の texld。 */
static const DWORD ps_dyn_texld_rep_break_after[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break の後の texld。 */
static const DWORD ps_dyn_texld_rep_break_before[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Cu, /* break */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* breakc のある rep の中。 */
static const DWORD ps_dyn_texld_rep_breakc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0201002Du, 0x80000000u, 0x80000001u, /* break_cmp */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* breakp のある loop の中。 */
static const DWORD ps_dyn_texld_loop_breakp[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000060u, 0xB0001000u, /* breakp */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break のある rep の後。 */
static const DWORD ps_dyn_texld_after_break_rep[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break のある内の rep の外の rep の中。 */
static const DWORD ps_dyn_texld_outer_of_break[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break のある rep の内の rep の中。 */
static const DWORD ps_dyn_texld_inner_of_break[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x00000027u, /* endrep */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の二つの texld。 */
static const DWORD ps_dyn_texld_two[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texld と dsx。 */
static const DWORD ps_dyn_texld_and_dsx[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x0200005Bu, 0x800F0002u, 0x80E40000u, /* dsx */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* call した先の r# の texld。 */
static const DWORD ps_dyn_texld_call[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz b0 の先。 */
static const DWORD ps_dyn_texld_callnz_bool[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40800u, /* callnz l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz p0.x の先。 */
static const DWORD ps_dyn_texld_callnz_pred[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x0200001Au, 0xA0E41000u, 0xB0001000u, /* callnz l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の call の先。 */
static const DWORD ps_dyn_texld_call_in_ifc[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0xA0000000u, /* if_cmp */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break のある rep の中の call の先。 */
static const DWORD ps_dyn_texld_call_in_break_rep[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼び出し先の break を持つ rep。 */
static const DWORD ps_dyn_texld_break_in_call[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000002Cu, /* break */
    1, 0x0000002Bu, /* endif */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの v# の texld。 */
static const DWORD ps_dyn_p_texld_plain[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000042u, 0x800F0002u, 0xB0E41000u, 0x90E40000u, 0xA0E40800u, /* (p0) texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの v# の dsx。 */
static const DWORD ps_dyn_p_dsx_input[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300005Bu, 0x800F0002u, 0xB0E41000u, 0x90E40000u, /* (p0) dsx */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きでない texld は if p0 の後。 */
static const DWORD ps_p_texld_r_after_if[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0001000u, /* if */
    1, 0x0000002Bu, /* endif */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* op 0x42 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の書く先が底の元。 */
static const DWORD ps_pow_same_base[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0000u, 0x80000000u, 0x80000001u, /* op 0x20 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の書く先が二つ目の元。 */
static const DWORD ps_lrp_second_same[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x800F0001u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* op 0x12 */
    3, 0x02000001u, 0x800F0800u, 0x80E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x4 の違う書く先。 */
static const DWORD ps_m4x4_wrong_mask[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* op 0x14 */
    3, 0x02000001u, 0x80070800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x80080800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x3 の違う書く先。 */
static const DWORD ps_m4x3_wrong_mask[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000015u, 0x80030002u, 0x80E40000u, 0xA0E40000u, /* op 0x15 */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x80080800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x4 の違う書く先。 */
static const DWORD ps_m3x4_wrong_mask[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000016u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* op 0x16 */
    3, 0x02000001u, 0x80070800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x80080800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x3 の違う書く先。 */
static const DWORD ps_m3x3_wrong_mask[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000017u, 0x80030002u, 0x80E40000u, 0xA0E40000u, /* op 0x17 */
    3, 0x02000001u, 0x80030800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x80080800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x2 の違う書く先。 */
static const DWORD ps_m3x2_wrong_mask[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000018u, 0x80010002u, 0x80E40000u, 0xA0E40000u, /* op 0x18 */
    3, 0x02000001u, 0x80010800u, 0x80E40002u, /* mov */
    3, 0x02000001u, 0x80080800u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp の書く先が r0。 */
static const DWORD ps_setp_temp_dest[] = {
    1, 0xFFFF0300u, /* 版 */
    4, 0x0301005Eu, 0x800F0000u, 0xA0E40000u, 0x80E40001u, /* setp r0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 へ log。 */
static const DWORD ps_log_mixed_out[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x800F0800u, 0x80E40000u, /* op 0x0F */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC[aL]。 */
static const DWORD ps_relative_output[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000001u, 0x800F2800u, 0xF0E40800u, 0xA0E40000u, /* mov oC[aL], c0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 符号を逆にした入力。 */
static const DWORD ps_input_neg[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0800u, 0x91E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 述語の入れ替えが違う。 */
static const DWORD ps_p_bad_swizzle[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000001u, 0x800F0800u, 0xB01B1000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 述語の !p0.xy。 */
static const DWORD ps_p_bad_swizzle_neg[] = {
    1, 0xFFFF0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000001u, 0x800F0800u, 0xBD041000u, 0xA0E40000u, /* (p0) mov oC0, c0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD ps_long_add[] = {
    4, 0x03000002u, 0x800F0800u, 0xA0E40000u, 0x80E40000u, /* op 0x02 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD ps_long_over[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD ps_long_far[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD ps_long_32767[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD ps_long_32768[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD fill_head[] = {
    1, 0xFFFF0300u, /* 版 */
    0,
};
static const DWORD fill_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    0,
};
typedef struct {
    const char *name;
    DWORD times;
    const DWORD *tail;
} PS3LONG;

static const PS3LONG LONG_SHADERS[] = {
    {"ps_long_add", 511, ps_long_add},
    {"ps_long_over", 512, ps_long_over},
    {"ps_long_far", 1000, ps_long_far},
    {"ps_long_32767", 32767, ps_long_32767},
    {"ps_long_32768", 32768, ps_long_32768},
};
#define LONG_COUNT (sizeof LONG_SHADERS / sizeof LONG_SHADERS[0])
typedef struct {
    const char *name;
    const DWORD *code;
} PS3SHADER;

static const PS3SHADER SHADERS[] = {
    {"ps_basic", ps_basic},
    {"ps_const_only", ps_const_only},
    {"ps_no_color", ps_no_color},
    {"ps_empty", ps_empty},
    {"ps_color_partial", ps_color_partial},
    {"ps_color_pieces", ps_color_pieces},
    {"ps_color1_only", ps_color1_only},
    {"ps_color_all", ps_color_all},
    {"ps_color_range", ps_color_range},
    {"ps_depth", ps_depth},
    {"ps_depth_x", ps_depth_x},
    {"ps_depth_mixed", ps_depth_mixed},
    {"ps_depth_add", ps_depth_add},
    {"ps_out_add", ps_out_add},
    {"ps_out_texld", ps_out_texld},
    {"ps_out_sat", ps_out_sat},
    {"ps_out_pp", ps_out_pp},
    {"ps_temp_pp", ps_temp_pp},
    {"ps_temp_centroid", ps_temp_centroid},
    {"ps_oc_read", ps_oc_read},
    {"ps_dcl_color", ps_dcl_color},
    {"ps_dcl_texcoord_pp", ps_dcl_texcoord_pp},
    {"ps_dcl_texcoord_centroid", ps_dcl_texcoord_centroid},
    {"ps_dcl_texcoord_sat", ps_dcl_texcoord_sat},
    {"ps_dcl_position", ps_dcl_position},
    {"ps_dcl_blendweight", ps_dcl_blendweight},
    {"ps_dcl_normal", ps_dcl_normal},
    {"ps_dcl_psize", ps_dcl_psize},
    {"ps_dcl_tangent", ps_dcl_tangent},
    {"ps_dcl_positiont", ps_dcl_positiont},
    {"ps_dcl_fog", ps_dcl_fog},
    {"ps_dcl_depth", ps_dcl_depth},
    {"ps_dcl_sample", ps_dcl_sample},
    {"ps_dcl_index15", ps_dcl_index15},
    {"ps_input_last", ps_input_last},
    {"ps_input_range", ps_input_range},
    {"ps_input_undeclared", ps_input_undeclared},
    {"ps_input_wider", ps_input_wider},
    {"ps_input_within", ps_input_within},
    {"ps_input_split", ps_input_split},
    {"ps_input_overlap", ps_input_overlap},
    {"ps_input_semantic_twice", ps_input_semantic_twice},
    {"ps_input_two_colors", ps_input_two_colors},
    {"ps_dcl_late", ps_dcl_late},
    {"ps_def_late", ps_def_late},
    {"ps_def_const", ps_def_const},
    {"ps_def_last", ps_def_last},
    {"ps_def_range", ps_def_range},
    {"ps_def_twice", ps_def_twice},
    {"ps_const_last", ps_const_last},
    {"ps_const_range", ps_const_range},
    {"ps_temp_last", ps_temp_last},
    {"ps_temp_range", ps_temp_range},
    {"ps_unwritten_temp", ps_unwritten_temp},
    {"ps_vpos", ps_vpos},
    {"ps_vpos_full", ps_vpos_full},
    {"ps_vpos_wider", ps_vpos_wider},
    {"ps_vpos_x", ps_vpos_x},
    {"ps_vpos_undeclared", ps_vpos_undeclared},
    {"ps_vface", ps_vface},
    {"ps_vface_mov", ps_vface_mov},
    {"ps_vface_undeclared", ps_vface_undeclared},
    {"ps_vface_if", ps_vface_if},
    {"ps_texld_2d", ps_texld_2d},
    {"ps_texld_cube", ps_texld_cube},
    {"ps_texld_volume", ps_texld_volume},
    {"ps_dcl_sampler_twice", ps_dcl_sampler_twice},
    {"ps_sampler_last", ps_sampler_last},
    {"ps_sampler_range", ps_sampler_range},
    {"ps_sampler_undeclared", ps_sampler_undeclared},
    {"ps_sampler_pp", ps_sampler_pp},
    {"ps_texld_swizzled_sampler", ps_texld_swizzled_sampler},
    {"ps_texld_const", ps_texld_const},
    {"ps_texld_mask", ps_texld_mask},
    {"ps_texld_sat", ps_texld_sat},
    {"ps_texld_neg_coordinate", ps_texld_neg_coordinate},
    {"ps_texld_swizzle_coordinate", ps_texld_swizzle_coordinate},
    {"ps_texldp", ps_texldp},
    {"ps_texldb", ps_texldb},
    {"ps_texldl", ps_texldl},
    {"ps_texldd", ps_texldd},
    {"ps_dependent", ps_dependent},
    {"ps_texkill", ps_texkill},
    {"ps_texkill_v", ps_texkill_v},
    {"ps_texkill_c", ps_texkill_c},
    {"ps_texkill_xy", ps_texkill_xy},
    {"ps_texkill_unwritten", ps_texkill_unwritten},
    {"ps_dsx", ps_dsx},
    {"ps_dsx_const", ps_dsx_const},
    {"ps_dsx_input", ps_dsx_input},
    {"ps_dsy", ps_dsy},
    {"ps_dsy_const", ps_dsy_const},
    {"ps_dsy_input", ps_dsy_input},
    {"ps_op_mov", ps_op_mov},
    {"ps_out_mov", ps_out_mov},
    {"ps_op_add", ps_op_add},
    {"ps_op_sub", ps_op_sub},
    {"ps_out_sub", ps_out_sub},
    {"ps_op_mad", ps_op_mad},
    {"ps_out_mad", ps_out_mad},
    {"ps_op_mul", ps_op_mul},
    {"ps_out_mul", ps_out_mul},
    {"ps_op_rcp", ps_op_rcp},
    {"ps_out_rcp", ps_out_rcp},
    {"ps_op_rsq", ps_op_rsq},
    {"ps_out_rsq", ps_out_rsq},
    {"ps_op_dp3", ps_op_dp3},
    {"ps_out_dp3", ps_out_dp3},
    {"ps_op_dp4", ps_op_dp4},
    {"ps_out_dp4", ps_out_dp4},
    {"ps_op_min", ps_op_min},
    {"ps_out_min", ps_out_min},
    {"ps_op_max", ps_op_max},
    {"ps_out_max", ps_out_max},
    {"ps_op_slt", ps_op_slt},
    {"ps_out_slt", ps_out_slt},
    {"ps_op_sge", ps_op_sge},
    {"ps_out_sge", ps_out_sge},
    {"ps_op_exp", ps_op_exp},
    {"ps_out_exp", ps_out_exp},
    {"ps_op_log", ps_op_log},
    {"ps_out_log", ps_out_log},
    {"ps_op_lit", ps_op_lit},
    {"ps_out_lit", ps_out_lit},
    {"ps_op_dst", ps_op_dst},
    {"ps_out_dst", ps_out_dst},
    {"ps_op_lrp", ps_op_lrp},
    {"ps_out_lrp", ps_out_lrp},
    {"ps_op_frc", ps_op_frc},
    {"ps_out_frc", ps_out_frc},
    {"ps_op_m4x4", ps_op_m4x4},
    {"ps_out_m4x4", ps_out_m4x4},
    {"ps_op_m4x3", ps_op_m4x3},
    {"ps_out_m4x3", ps_out_m4x3},
    {"ps_op_m3x4", ps_op_m3x4},
    {"ps_out_m3x4", ps_out_m3x4},
    {"ps_op_m3x3", ps_op_m3x3},
    {"ps_out_m3x3", ps_out_m3x3},
    {"ps_op_m3x2", ps_op_m3x2},
    {"ps_out_m3x2", ps_out_m3x2},
    {"ps_op_pow", ps_op_pow},
    {"ps_out_pow", ps_out_pow},
    {"ps_op_crs", ps_op_crs},
    {"ps_out_crs", ps_out_crs},
    {"ps_op_sgn", ps_op_sgn},
    {"ps_out_sgn", ps_out_sgn},
    {"ps_op_abs", ps_op_abs},
    {"ps_out_abs", ps_out_abs},
    {"ps_op_nrm", ps_op_nrm},
    {"ps_out_nrm", ps_out_nrm},
    {"ps_op_sincos", ps_op_sincos},
    {"ps_out_sincos", ps_out_sincos},
    {"ps_op_mova", ps_op_mova},
    {"ps_out_mova", ps_out_mova},
    {"ps_op_expp", ps_op_expp},
    {"ps_out_expp", ps_out_expp},
    {"ps_op_logp", ps_op_logp},
    {"ps_out_logp", ps_out_logp},
    {"ps_op_cnd", ps_op_cnd},
    {"ps_out_cnd", ps_out_cnd},
    {"ps_op_cmp", ps_op_cmp},
    {"ps_out_cmp", ps_out_cmp},
    {"ps_op_dp2add", ps_op_dp2add},
    {"ps_out_dp2add", ps_out_dp2add},
    {"ps_dp2add_mixed", ps_dp2add_mixed},
    {"ps_two_constants", ps_two_constants},
    {"ps_two_inputs", ps_two_inputs},
    {"ps_input_and_vpos", ps_input_and_vpos},
    {"ps_scalar_rcp_mixed", ps_scalar_rcp_mixed},
    {"ps_scalar_rsq_mixed", ps_scalar_rsq_mixed},
    {"ps_scalar_exp_mixed", ps_scalar_exp_mixed},
    {"ps_scalar_log_mixed", ps_scalar_log_mixed},
    {"ps_scalar_pow_mixed", ps_scalar_pow_mixed},
    {"ps_nrm_mask", ps_nrm_mask},
    {"ps_sincos_mask", ps_sincos_mask},
    {"ps_pow_same_exponent", ps_pow_same_exponent},
    {"ps_crs_same", ps_crs_same},
    {"ps_m4x4_same", ps_m4x4_same},
    {"ps_lrp_same", ps_lrp_same},
    {"ps_nrm_same", ps_nrm_same},
    {"ps_sincos_same", ps_sincos_same},
    {"ps_source_abs", ps_source_abs},
    {"ps_source_negabs", ps_source_negabs},
    {"ps_saturate", ps_saturate},
    {"ps_relative_input", ps_relative_input},
    {"ps_relative_input_outside", ps_relative_input_outside},
    {"ps_relative_const", ps_relative_const},
    {"ps_al_source", ps_al_source},
    {"ps_setp", ps_setp},
    {"ps_setp_not", ps_setp_not},
    {"ps_pred_unwritten", ps_pred_unwritten},
    {"ps_setp_two_constants", ps_setp_two_constants},
    {"ps_setp_t_gt", ps_setp_t_gt},
    {"ps_ifc_t_gt", ps_ifc_t_gt},
    {"ps_setp_t_eq", ps_setp_t_eq},
    {"ps_ifc_t_eq", ps_ifc_t_eq},
    {"ps_setp_t_ge", ps_setp_t_ge},
    {"ps_ifc_t_ge", ps_ifc_t_ge},
    {"ps_setp_t_lt", ps_setp_t_lt},
    {"ps_ifc_t_lt", ps_ifc_t_lt},
    {"ps_setp_t_ne", ps_setp_t_ne},
    {"ps_ifc_t_ne", ps_ifc_t_ne},
    {"ps_setp_t_le", ps_setp_t_le},
    {"ps_ifc_t_le", ps_ifc_t_le},
    {"ps_if_bool", ps_if_bool},
    {"ps_if_pred", ps_if_pred},
    {"ps_if_notpred", ps_if_notpred},
    {"ps_if_pred_full", ps_if_pred_full},
    {"ps_ifc_mixed", ps_ifc_mixed},
    {"ps_break_rep", ps_break_rep},
    {"ps_break_loop", ps_break_loop},
    {"ps_break_pred", ps_break_pred},
    {"ps_breakp_full", ps_breakp_full},
    {"ps_break_outside", ps_break_outside},
    {"ps_breakc_outside", ps_breakc_outside},
    {"ps_loop_depth4", ps_loop_depth4},
    {"ps_rep_depth4", ps_rep_depth4},
    {"ps_call_depth4", ps_call_depth4},
    {"ps_loop_depth5", ps_loop_depth5},
    {"ps_rep_depth5", ps_rep_depth5},
    {"ps_call_depth5", ps_call_depth5},
    {"ps_if_depth24", ps_if_depth24},
    {"ps_ifc_depth24", ps_ifc_depth24},
    {"ps_if_depth25", ps_if_depth25},
    {"ps_ifc_depth25", ps_ifc_depth25},
    {"ps_call_basic", ps_call_basic},
    {"ps_callnz_bool", ps_callnz_bool},
    {"ps_callnz_pred", ps_callnz_pred},
    {"ps_label_2047", ps_label_2047},
    {"ps_label_2048", ps_label_2048},
    {"ps_ret_in_if", ps_ret_in_if},
    {"ps_after_ret", ps_after_ret},
    {"ps_ret_alone", ps_ret_alone},
    {"ps_label_no_ret_before", ps_label_no_ret_before},
    {"ps_label_unused", ps_label_unused},
    {"ps_call_undefined", ps_call_undefined},
    {"ps_label_no_ret", ps_label_no_ret},
    {"ps_call_backward", ps_call_backward},
    {"ps_al_outside", ps_al_outside},
    {"ps_loop_unclosed", ps_loop_unclosed},
    {"ps_if_unclosed", ps_if_unclosed},
    {"ps_endloop_alone", ps_endloop_alone},
    {"ps_else_alone", ps_else_alone},
    {"ps_endif_alone", ps_endif_alone},
    {"ps_rep_range", ps_rep_range},
    {"ps_rep_endloop", ps_rep_endloop},
    {"ps_loop_endrep", ps_loop_endrep},
    {"ps_defs", ps_defs},
    {"ps_texld_in_loop", ps_texld_in_loop},
    {"ps_texld_in_ifc", ps_texld_in_ifc},
    {"ps_dsx_in_ifc", ps_dsx_in_ifc},
    {"ps_texkill_in_if", ps_texkill_in_if},
    {"ps_output_in_if", ps_output_in_if},
    {"ps_p_mov", ps_p_mov},
    {"ps_p_add", ps_p_add},
    {"ps_p_sub", ps_p_sub},
    {"ps_p_mad", ps_p_mad},
    {"ps_p_mul", ps_p_mul},
    {"ps_p_rcp", ps_p_rcp},
    {"ps_p_rsq", ps_p_rsq},
    {"ps_p_dp3", ps_p_dp3},
    {"ps_p_dp4", ps_p_dp4},
    {"ps_p_min", ps_p_min},
    {"ps_p_max", ps_p_max},
    {"ps_p_slt", ps_p_slt},
    {"ps_p_sge", ps_p_sge},
    {"ps_p_exp", ps_p_exp},
    {"ps_p_log", ps_p_log},
    {"ps_p_lit", ps_p_lit},
    {"ps_p_dst", ps_p_dst},
    {"ps_p_lrp", ps_p_lrp},
    {"ps_p_frc", ps_p_frc},
    {"ps_p_m4x4", ps_p_m4x4},
    {"ps_p_m4x3", ps_p_m4x3},
    {"ps_p_m3x4", ps_p_m3x4},
    {"ps_p_m3x3", ps_p_m3x3},
    {"ps_p_m3x2", ps_p_m3x2},
    {"ps_p_pow", ps_p_pow},
    {"ps_p_crs", ps_p_crs},
    {"ps_p_sgn", ps_p_sgn},
    {"ps_p_abs", ps_p_abs},
    {"ps_p_nrm", ps_p_nrm},
    {"ps_p_sincos", ps_p_sincos},
    {"ps_p_expp", ps_p_expp},
    {"ps_p_logp", ps_p_logp},
    {"ps_p_cnd", ps_p_cnd},
    {"ps_p_cmp", ps_p_cmp},
    {"ps_p_dp2add", ps_p_dp2add},
    {"ps_p_texld", ps_p_texld},
    {"ps_p_texldl", ps_p_texldl},
    {"ps_p_texkill", ps_p_texkill},
    {"ps_p_dsx", ps_p_dsx},
    {"ps_vface_cmp", ps_vface_cmp},
    {"ps_vface_cmp_neg", ps_vface_cmp_neg},
    {"ps_vface_cmp_second", ps_vface_cmp_second},
    {"ps_vface_ifc", ps_vface_ifc},
    {"ps_vface_breakc", ps_vface_breakc},
    {"ps_vface_setp", ps_vface_setp},
    {"ps_vface_add", ps_vface_add},
    {"ps_vface_dcl_x", ps_vface_dcl_x},
    {"ps_dcl_position1", ps_dcl_position1},
    {"ps_dcl_color2", ps_dcl_color2},
    {"ps_vpos_in_add", ps_vpos_in_add},
    {"ps_texldd_temps", ps_texldd_temps},
    {"ps_texldd_inputs", ps_texldd_inputs},
    {"ps_depth_texld", ps_depth_texld},
    {"ps_depth_twice", ps_depth_twice},
    {"ps_depth_read", ps_depth_read},
    {"ps_oc_sincos_mask", ps_oc_sincos_mask},
    {"ps_dyn_texld_static_if", ps_dyn_texld_static_if},
    {"ps_dyn_texld_ifc", ps_dyn_texld_ifc},
    {"ps_dyn_texld_ifc_else", ps_dyn_texld_ifc_else},
    {"ps_dyn_texld_after_ifc", ps_dyn_texld_after_ifc},
    {"ps_dyn_texld_static_in_ifc", ps_dyn_texld_static_in_ifc},
    {"ps_dyn_texld_ifp", ps_dyn_texld_ifp},
    {"ps_dyn_texldb_ifc", ps_dyn_texldb_ifc},
    {"ps_dyn_texldp_ifc", ps_dyn_texldp_ifc},
    {"ps_dyn_texldl_ifc", ps_dyn_texldl_ifc},
    {"ps_dyn_texldd_ifc", ps_dyn_texldd_ifc},
    {"ps_dyn_texld_const_ifc", ps_dyn_texld_const_ifc},
    {"ps_dyn_dsy_ifc", ps_dyn_dsy_ifc},
    {"ps_dyn_dsx_input_ifc", ps_dyn_dsx_input_ifc},
    {"ps_dyn_texkill_ifc", ps_dyn_texkill_ifc},
    {"ps_dyn_texld_rep", ps_dyn_texld_rep},
    {"ps_dyn_texld_rep_break_after", ps_dyn_texld_rep_break_after},
    {"ps_dyn_texld_rep_break_before", ps_dyn_texld_rep_break_before},
    {"ps_dyn_texld_rep_breakc", ps_dyn_texld_rep_breakc},
    {"ps_dyn_texld_loop_breakp", ps_dyn_texld_loop_breakp},
    {"ps_dyn_texld_after_break_rep", ps_dyn_texld_after_break_rep},
    {"ps_dyn_texld_outer_of_break", ps_dyn_texld_outer_of_break},
    {"ps_dyn_texld_inner_of_break", ps_dyn_texld_inner_of_break},
    {"ps_dyn_texld_two", ps_dyn_texld_two},
    {"ps_dyn_texld_and_dsx", ps_dyn_texld_and_dsx},
    {"ps_dyn_texld_call", ps_dyn_texld_call},
    {"ps_dyn_texld_callnz_bool", ps_dyn_texld_callnz_bool},
    {"ps_dyn_texld_callnz_pred", ps_dyn_texld_callnz_pred},
    {"ps_dyn_texld_call_in_ifc", ps_dyn_texld_call_in_ifc},
    {"ps_dyn_texld_call_in_break_rep", ps_dyn_texld_call_in_break_rep},
    {"ps_dyn_texld_break_in_call", ps_dyn_texld_break_in_call},
    {"ps_dyn_p_texld_plain", ps_dyn_p_texld_plain},
    {"ps_dyn_p_dsx_input", ps_dyn_p_dsx_input},
    {"ps_p_texld_r_after_if", ps_p_texld_r_after_if},
    {"ps_pow_same_base", ps_pow_same_base},
    {"ps_lrp_second_same", ps_lrp_second_same},
    {"ps_m4x4_wrong_mask", ps_m4x4_wrong_mask},
    {"ps_m4x3_wrong_mask", ps_m4x3_wrong_mask},
    {"ps_m3x4_wrong_mask", ps_m3x4_wrong_mask},
    {"ps_m3x3_wrong_mask", ps_m3x3_wrong_mask},
    {"ps_m3x2_wrong_mask", ps_m3x2_wrong_mask},
    {"ps_setp_temp_dest", ps_setp_temp_dest},
    {"ps_log_mixed_out", ps_log_mixed_out},
    {"ps_relative_output", ps_relative_output},
    {"ps_input_neg", ps_input_neg},
    {"ps_p_bad_swizzle", ps_p_bad_swizzle},
    {"ps_p_bad_swizzle_neg", ps_p_bad_swizzle_neg},
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])
