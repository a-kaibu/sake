/* [`d3d9sm3.c`] の渡す、3.0 の頂点シェーダーの命令の列。 */
/* 入力の位置を出力の位置へ写す。 */
static const DWORD basic[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 出力を宣言しない。 */
static const DWORD no_output_dcl[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 位置の出力が無い。 */
static const DWORD no_position[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 位置の一部だけを書く。 */
static const DWORD position_partial[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE0030000u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* xy だけを宣言した位置。 */
static const DWORD position_mask[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE0030000u, /* dcl o0 */
    3, 0x02000001u, 0xE0030000u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 3.0 の oPos。 */
static const DWORD opos[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 3.0 の oD0。 */
static const DWORD od[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xD00F0000u, 0xA0E40000u, /* mov oD0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言しない o1 を書く。 */
static const DWORD output_undeclared[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言して書かない o1。 */
static const DWORD output_unwritten[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000005u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言の一部だけを書く o1。 */
static const DWORD output_partly[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000005u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE0010001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言の外の成分を書く。 */
static const DWORD output_wider[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000005u, 0xE0030001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ意味の二つの出力。 */
static const DWORD semantic_twice[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの出力を二つの意味で分ける。 */
static const DWORD register_split[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000005u, 0xE0030001u, /* dcl o1 */
    3, 0x0200001Fu, 0x80010005u, 0xE00C0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 成分の重なる二度の宣言。 */
static const DWORD register_overlap[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000005u, 0xE00F0001u, /* dcl o1 */
    3, 0x0200001Fu, 0x80010005u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言しない v1 を読む。 */
static const DWORD input_undeclared[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ意味の二つの入力。 */
static const DWORD input_semantic_twice[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ入力の二度の宣言。 */
static const DWORD input_register_twice[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000003u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* v15。 */
static const DWORD input_last[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F000Fu, /* dcl v15 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0x90E4000Fu, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* v16。 */
static const DWORD input_range[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000005u, 0x900F0010u, /* dcl v16 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* o11。 */
static const DWORD output_last[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000005u, 0xE00F000Bu, /* dcl o11 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F000Bu, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* o12。 */
static const DWORD output_range[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000005u, 0xE00F000Cu, /* dcl o12 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F000Cu, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の後の dcl。 */
static const DWORD dcl_late[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x0200001Fu, 0x80000005u, 0xE00F0001u, /* dcl o1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* psize を x で宣言する。 */
static const DWORD psize_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000004u, 0xE0010001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE0010001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* psize を全ての成分で宣言する。 */
static const DWORD psize_full[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000004u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* fog の出力。 */
static const DWORD fog[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x8000000Bu, 0xE0010001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE0010001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* depth の出力。 */
static const DWORD depth[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x8000000Cu, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r31。 */
static const DWORD temp_last[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F001Fu, 0xA0E40000u, /* mov */
    3, 0x02000001u, 0xE00F0000u, 0x80E4001Fu, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r32。 */
static const DWORD temp_range[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0020u, 0xA0E40000u, /* mov */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* c255。 */
static const DWORD const_last[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E400FFu, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* c256。 */
static const DWORD const_range[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40100u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* a0 の相対の番地。 */
static const DWORD mova[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200002Eu, 0xB0010000u, 0xA0E40001u, /* mova a0.x, c1 */
    4, 0x03000001u, 0xE00F0000u, 0xA0E42000u, 0xB0000000u, /* mov o0, c[a0.x] */
    1, 0x0000FFFFu, /* end */
    0,
};
/* マクロでない sincos。 */
static const DWORD sincos[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000025u, 0x80030000u, 0xA0000000u, /* sincos r0.xy, c0.x */
    3, 0x02000001u, 0xE0030000u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0xE00C0000u, 0xA0E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 頂点のテクスチャ。 */
static const DWORD texldl[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x0300005Fu, 0x800F0000u, 0xA0E40000u, 0xA0E40800u, /* texldl r0, c0, s0 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 宣言しない標本。 */
static const DWORD sampler_undeclared[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x0300005Fu, 0x800F0000u, 0xA0E40000u, 0xA0E40800u, /* texldl r0, c0, s0 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* s3。 */
static const DWORD sampler_last[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0803u, /* dcl_2d s3 */
    4, 0x0300005Fu, 0x800F0000u, 0xA0E40000u, 0xA0E40803u, /* texldl r0, c0, s3 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* s4。 */
static const DWORD sampler_range[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0804u, /* dcl_2d s4 */
    4, 0x0300005Fu, 0x800F0000u, 0xA0E40000u, 0xA0E40804u, /* texldl r0, c0, s4 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add の命令。 */
static const DWORD op_add[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* add */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sub の命令。 */
static const DWORD op_sub[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000003u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* sub */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mad の命令。 */
static const DWORD op_mad[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mul の命令。 */
static const DWORD op_mul[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* mul */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp の命令。 */
static const DWORD op_rcp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x800F0002u, 0x80000000u, /* rcp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq の命令。 */
static const DWORD op_rsq[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x800F0002u, 0x80000000u, /* rsq */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp3 の命令。 */
static const DWORD op_dp3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dp3 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp4 の命令。 */
static const DWORD op_dp4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dp4 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* min の命令。 */
static const DWORD op_min[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* min */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* max の命令。 */
static const DWORD op_max[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* max */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* slt の命令。 */
static const DWORD op_slt[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* slt */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sge の命令。 */
static const DWORD op_sge[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* sge */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp の命令。 */
static const DWORD op_exp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x800F0002u, 0x80000000u, /* exp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* log の命令。 */
static const DWORD op_log[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x800F0002u, 0x80000000u, /* log */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lit の命令。 */
static const DWORD op_lit[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0x800F0002u, 0x80E40000u, /* lit */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dst の命令。 */
static const DWORD op_dst[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dst */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の命令。 */
static const DWORD op_lrp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* frc の命令。 */
static const DWORD op_frc[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x80030002u, 0x80E40000u, /* frc */
    3, 0x02000001u, 0xE0030000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x4 の命令。 */
static const DWORD op_m4x4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0x800F0002u, 0x80E40000u, 0xA0E40000u, /* m4x4 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x3 の命令。 */
static const DWORD op_m4x3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000015u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* m4x3 */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x4 の命令。 */
static const DWORD op_m3x4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000016u, 0x800F0002u, 0x80E40000u, 0xA0E40000u, /* m3x4 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x3 の命令。 */
static const DWORD op_m3x3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000017u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* m3x3 */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x2 の命令。 */
static const DWORD op_m3x2[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000018u, 0x80030002u, 0x80E40000u, 0xA0E40000u, /* m3x2 */
    3, 0x02000001u, 0xE0030000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の命令。 */
static const DWORD op_pow[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0002u, 0x80000000u, 0x80000001u, /* pow */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs の命令。 */
static const DWORD op_crs[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80070002u, 0x80E40000u, 0x80E40001u, /* crs */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sgn の命令。 */
static const DWORD op_sgn[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0x800F0002u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* abs の命令。 */
static const DWORD op_abs[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0x800F0002u, 0x80E40000u, /* abs */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm の命令。 */
static const DWORD op_nrm[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x800F0002u, 0x80E40000u, /* nrm */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* expp の命令。 */
static const DWORD op_expp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0x800F0002u, 0x80000000u, /* expp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* logp の命令。 */
static const DWORD op_logp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0x800F0002u, 0x80000000u, /* logp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* frc で全ての成分を書く。 */
static const DWORD frc_full[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x800F0002u, 0x80E40000u, /* op 0x13 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二つの定数を読む。 */
static const DWORD two_constants[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x03000002u, 0x800F0002u, 0xA0E40000u, 0xA0E40001u, /* op 0x02 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 三つの定数を読む。 */
static const DWORD three_constants[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    5, 0x04000004u, 0x800F0002u, 0xA0E40000u, 0xA0E40001u, 0xA0E40002u, /* op 0x04 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二つの入力を読む。 */
static const DWORD two_inputs[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000003u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x03000002u, 0x800F0002u, 0x90E40000u, 0x90E40001u, /* op 0x02 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp の元が一つの成分でない。 */
static const DWORD scalar_mixed[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x800F0002u, 0x80E40000u, /* op 0x06 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない一時レジスタを読む。 */
static const DWORD unwritten_temp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x03000002u, 0x800F0002u, 0x80E40005u, 0x90E40000u, /* op 0x02 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _sat の書く先。 */
static const DWORD saturate[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x801F0002u, 0x80E40000u, /* mov_sat r2, r0 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 絶対値の元。 */
static const DWORD source_abs[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x8BE40000u, /* mov r2, r0_abs */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 符号を逆にした絶対値の元。 */
static const DWORD source_negabs[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x8CE40000u, /* mov r2, -r0_abs */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない a0 の相対の番地。 */
static const DWORD relative_a0_unwritten[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x03000001u, 0xE00F0000u, 0xA0E42000u, 0xB0000000u, /* mov o0, c[a0.x] */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mova でない mov で a0 を書く。 */
static const DWORD mova_float[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xB0010000u, 0xA0E40001u, /* mov a0.x, c1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* blendweight の入力と出力。 */
static const DWORD usage_blendweight[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000001u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000001u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* blendindices の入力と出力。 */
static const DWORD usage_blendindices[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000002u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000002u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* normal の入力と出力。 */
static const DWORD usage_normal[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000003u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000003u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* tangent の入力と出力。 */
static const DWORD usage_tangent[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000006u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000006u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* binormal の入力と出力。 */
static const DWORD usage_binormal[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000007u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000007u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* color の入力と出力。 */
static const DWORD usage_color[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x8000000Au, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x8000000Au, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* xy だけを宣言した入力の xy を読む。 */
static const DWORD input_partial[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x90030000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0x90440000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* xy だけを宣言した入力の全てを読む。 */
static const DWORD input_partial_over[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x90030000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0x90E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの出力を二度に分けて書く。 */
static const DWORD output_two_writes[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE0030000u, 0xA0E40000u, /* mov */
    3, 0x02000001u, 0xE00C0000u, 0xA0E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 符号を逆にした元。 */
static const DWORD negate3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x81E40000u, /* mov */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mova の後の相対の番地。 */
static const DWORD mova_relative[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200002Eu, 0xB00F0000u, 0xA0E40001u, /* mova a0, c1 */
    4, 0x03000001u, 0xE00F0000u, 0xA0E42000u, 0xB0550000u, /* mov o0, c[a0.y] */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 頂点の texld。 */
static const DWORD texld3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x03000042u, 0x800F0000u, 0xA0E40000u, 0xA0E40800u, /* texld r0, c0, s0 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* cube の標本。 */
static const DWORD sampler_cube[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u, /* dcl_cube s0 */
    4, 0x0300005Fu, 0x800F0000u, 0xA0E40000u, 0xA0E40800u, /* texldl r0, c0, s0 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* volume の標本。 */
static const DWORD sampler_volume[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0800u, /* dcl_volume s0 */
    4, 0x0300005Fu, 0x800F0000u, 0xA0E40000u, 0xA0E40800u, /* texldl r0, c0, s0 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* psize へ一つの成分を並べて書く。 */
static const DWORD psize_replicate[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000004u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0xA0000000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mov の一部の成分。 */
static const DWORD m_mov_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x80010002u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mov の一部の成分。 */
static const DWORD m_mov_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x80060002u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mov の一部の成分。 */
static const DWORD m_mov_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x80080002u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mov の一部の成分。 */
static const DWORD m_mov_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x80070002u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add の一部の成分。 */
static const DWORD m_add_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x80010002u, 0x80E40000u, 0x80E40001u, /* add */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add の一部の成分。 */
static const DWORD m_add_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x80060002u, 0x80E40000u, 0x80E40001u, /* add */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add の一部の成分。 */
static const DWORD m_add_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x80080002u, 0x80E40000u, 0x80E40001u, /* add */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add の一部の成分。 */
static const DWORD m_add_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x80070002u, 0x80E40000u, 0x80E40001u, /* add */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mul の一部の成分。 */
static const DWORD m_mul_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0x80010002u, 0x80E40000u, 0x80E40001u, /* mul */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mul の一部の成分。 */
static const DWORD m_mul_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0x80060002u, 0x80E40000u, 0x80E40001u, /* mul */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mul の一部の成分。 */
static const DWORD m_mul_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0x80080002u, 0x80E40000u, 0x80E40001u, /* mul */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mul の一部の成分。 */
static const DWORD m_mul_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0x80070002u, 0x80E40000u, 0x80E40001u, /* mul */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mad の一部の成分。 */
static const DWORD m_mad_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x80010002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mad の一部の成分。 */
static const DWORD m_mad_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x80060002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mad の一部の成分。 */
static const DWORD m_mad_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x80080002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mad の一部の成分。 */
static const DWORD m_mad_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x80070002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp3 の一部の成分。 */
static const DWORD m_dp3_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0x80010002u, 0x80E40000u, 0x80E40001u, /* dp3 */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp3 の一部の成分。 */
static const DWORD m_dp3_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0x80060002u, 0x80E40000u, 0x80E40001u, /* dp3 */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp3 の一部の成分。 */
static const DWORD m_dp3_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0x80080002u, 0x80E40000u, 0x80E40001u, /* dp3 */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp3 の一部の成分。 */
static const DWORD m_dp3_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0x80070002u, 0x80E40000u, 0x80E40001u, /* dp3 */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp4 の一部の成分。 */
static const DWORD m_dp4_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0x80010002u, 0x80E40000u, 0x80E40001u, /* dp4 */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp4 の一部の成分。 */
static const DWORD m_dp4_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0x80060002u, 0x80E40000u, 0x80E40001u, /* dp4 */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp4 の一部の成分。 */
static const DWORD m_dp4_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0x80080002u, 0x80E40000u, 0x80E40001u, /* dp4 */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp4 の一部の成分。 */
static const DWORD m_dp4_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0x80070002u, 0x80E40000u, 0x80E40001u, /* dp4 */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の一部の成分。 */
static const DWORD m_lrp_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x80010002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の一部の成分。 */
static const DWORD m_lrp_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x80060002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の一部の成分。 */
static const DWORD m_lrp_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x80080002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の一部の成分。 */
static const DWORD m_lrp_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x80070002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の一部の成分。 */
static const DWORD m_pow_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x80010002u, 0x80000000u, 0x80000001u, /* pow */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の一部の成分。 */
static const DWORD m_pow_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x80060002u, 0x80000000u, 0x80000001u, /* pow */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の一部の成分。 */
static const DWORD m_pow_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x80080002u, 0x80000000u, 0x80000001u, /* pow */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の一部の成分。 */
static const DWORD m_pow_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x80070002u, 0x80000000u, 0x80000001u, /* pow */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* frc の一部の成分。 */
static const DWORD m_frc_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x80010002u, 0x80E40000u, /* frc */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* frc の一部の成分。 */
static const DWORD m_frc_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x80060002u, 0x80E40000u, /* frc */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* frc の一部の成分。 */
static const DWORD m_frc_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x80080002u, 0x80E40000u, /* frc */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* frc の一部の成分。 */
static const DWORD m_frc_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x80070002u, 0x80E40000u, /* frc */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm の一部の成分。 */
static const DWORD m_nrm_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x80010002u, 0x80E40000u, /* nrm */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm の一部の成分。 */
static const DWORD m_nrm_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x80060002u, 0x80E40000u, /* nrm */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm の一部の成分。 */
static const DWORD m_nrm_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x80080002u, 0x80E40000u, /* nrm */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm の一部の成分。 */
static const DWORD m_nrm_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x80070002u, 0x80E40000u, /* nrm */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ定数を二度読む。 */
static const DWORD same_constant[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x03000002u, 0x800F0002u, 0xA0E40000u, 0xA0E40000u, /* op 0x02 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 相対の番地と別の定数。 */
static const DWORD relative_and_constant[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    5, 0x04000002u, 0x800F0002u, 0xA0E42000u, 0xB0000000u, 0xA0E40001u, /* add r2, c[a0.x], c1 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* def の後の定数の読み。 */
static const DWORD def_alone[] = {
    1, 0xFFFE0300u, /* 版 */
    6, 0x05000051u, 0xA00F0000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* defi と defb。 */
static const DWORD defi_defb[] = {
    1, 0xFFFE0300u, /* 版 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000001u, 0x00000000u, /* defi i0 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000001u, /* defb b0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp の一部の成分。 */
static const DWORD m_rcp_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x80010002u, 0x80000000u, /* rcp */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp の一部の成分。 */
static const DWORD m_rcp_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x80060002u, 0x80000000u, /* rcp */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp の一部の成分。 */
static const DWORD m_rcp_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x80080002u, 0x80000000u, /* rcp */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp の一部の成分。 */
static const DWORD m_rcp_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x80070002u, 0x80000000u, /* rcp */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq の一部の成分。 */
static const DWORD m_rsq_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x80010002u, 0x80000000u, /* rsq */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq の一部の成分。 */
static const DWORD m_rsq_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x80060002u, 0x80000000u, /* rsq */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq の一部の成分。 */
static const DWORD m_rsq_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x80080002u, 0x80000000u, /* rsq */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq の一部の成分。 */
static const DWORD m_rsq_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x80070002u, 0x80000000u, /* rsq */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* min の一部の成分。 */
static const DWORD m_min_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0x80010002u, 0x80E40000u, 0x80E40001u, /* min */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* min の一部の成分。 */
static const DWORD m_min_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0x80060002u, 0x80E40000u, 0x80E40001u, /* min */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* min の一部の成分。 */
static const DWORD m_min_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0x80080002u, 0x80E40000u, 0x80E40001u, /* min */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* min の一部の成分。 */
static const DWORD m_min_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0x80070002u, 0x80E40000u, 0x80E40001u, /* min */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* max の一部の成分。 */
static const DWORD m_max_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0x80010002u, 0x80E40000u, 0x80E40001u, /* max */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* max の一部の成分。 */
static const DWORD m_max_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0x80060002u, 0x80E40000u, 0x80E40001u, /* max */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* max の一部の成分。 */
static const DWORD m_max_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0x80080002u, 0x80E40000u, 0x80E40001u, /* max */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* max の一部の成分。 */
static const DWORD m_max_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0x80070002u, 0x80E40000u, 0x80E40001u, /* max */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* slt の一部の成分。 */
static const DWORD m_slt_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0x80010002u, 0x80E40000u, 0x80E40001u, /* slt */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* slt の一部の成分。 */
static const DWORD m_slt_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0x80060002u, 0x80E40000u, 0x80E40001u, /* slt */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* slt の一部の成分。 */
static const DWORD m_slt_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0x80080002u, 0x80E40000u, 0x80E40001u, /* slt */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* slt の一部の成分。 */
static const DWORD m_slt_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0x80070002u, 0x80E40000u, 0x80E40001u, /* slt */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sge の一部の成分。 */
static const DWORD m_sge_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0x80010002u, 0x80E40000u, 0x80E40001u, /* sge */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sge の一部の成分。 */
static const DWORD m_sge_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0x80060002u, 0x80E40000u, 0x80E40001u, /* sge */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sge の一部の成分。 */
static const DWORD m_sge_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0x80080002u, 0x80E40000u, 0x80E40001u, /* sge */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sge の一部の成分。 */
static const DWORD m_sge_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0x80070002u, 0x80E40000u, 0x80E40001u, /* sge */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp の一部の成分。 */
static const DWORD m_exp_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x80010002u, 0x80000000u, /* exp */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp の一部の成分。 */
static const DWORD m_exp_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x80060002u, 0x80000000u, /* exp */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp の一部の成分。 */
static const DWORD m_exp_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x80080002u, 0x80000000u, /* exp */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp の一部の成分。 */
static const DWORD m_exp_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x80070002u, 0x80000000u, /* exp */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* log の一部の成分。 */
static const DWORD m_log_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x80010002u, 0x80000000u, /* log */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* log の一部の成分。 */
static const DWORD m_log_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x80060002u, 0x80000000u, /* log */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* log の一部の成分。 */
static const DWORD m_log_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x80080002u, 0x80000000u, /* log */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* log の一部の成分。 */
static const DWORD m_log_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x80070002u, 0x80000000u, /* log */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lit の一部の成分。 */
static const DWORD m_lit_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0x80010002u, 0x80E40000u, /* lit */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lit の一部の成分。 */
static const DWORD m_lit_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0x80060002u, 0x80E40000u, /* lit */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lit の一部の成分。 */
static const DWORD m_lit_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0x80080002u, 0x80E40000u, /* lit */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lit の一部の成分。 */
static const DWORD m_lit_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0x80070002u, 0x80E40000u, /* lit */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dst の一部の成分。 */
static const DWORD m_dst_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0x80010002u, 0x80E40000u, 0x80E40001u, /* dst */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dst の一部の成分。 */
static const DWORD m_dst_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0x80060002u, 0x80E40000u, 0x80E40001u, /* dst */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dst の一部の成分。 */
static const DWORD m_dst_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0x80080002u, 0x80E40000u, 0x80E40001u, /* dst */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dst の一部の成分。 */
static const DWORD m_dst_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0x80070002u, 0x80E40000u, 0x80E40001u, /* dst */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sgn の一部の成分。 */
static const DWORD m_sgn_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0x80010002u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sgn の一部の成分。 */
static const DWORD m_sgn_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0x80060002u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sgn の一部の成分。 */
static const DWORD m_sgn_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0x80080002u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sgn の一部の成分。 */
static const DWORD m_sgn_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0x80070002u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* abs の一部の成分。 */
static const DWORD m_abs_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0x80010002u, 0x80E40000u, /* abs */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* abs の一部の成分。 */
static const DWORD m_abs_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0x80060002u, 0x80E40000u, /* abs */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* abs の一部の成分。 */
static const DWORD m_abs_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0x80080002u, 0x80E40000u, /* abs */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* abs の一部の成分。 */
static const DWORD m_abs_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0x80070002u, 0x80E40000u, /* abs */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs の一部の成分。 */
static const DWORD m_crs_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80010002u, 0x80E40000u, 0x80E40001u, /* crs */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs の一部の成分。 */
static const DWORD m_crs_y[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80020002u, 0x80E40000u, 0x80E40001u, /* crs */
    3, 0x02000001u, 0xE0020000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs の一部の成分。 */
static const DWORD m_crs_xy[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80030002u, 0x80E40000u, 0x80E40001u, /* crs */
    3, 0x02000001u, 0xE0030000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs の一部の成分。 */
static const DWORD m_crs_z[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80040002u, 0x80E40000u, 0x80E40001u, /* crs */
    3, 0x02000001u, 0xE0040000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* expp の一部の成分。 */
static const DWORD m_expp_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0x80010002u, 0x80000000u, /* expp */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* expp の一部の成分。 */
static const DWORD m_expp_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0x80060002u, 0x80000000u, /* expp */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* expp の一部の成分。 */
static const DWORD m_expp_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0x80080002u, 0x80000000u, /* expp */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* expp の一部の成分。 */
static const DWORD m_expp_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0x80070002u, 0x80000000u, /* expp */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* logp の一部の成分。 */
static const DWORD m_logp_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0x80010002u, 0x80000000u, /* logp */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* logp の一部の成分。 */
static const DWORD m_logp_yz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0x80060002u, 0x80000000u, /* logp */
    3, 0x02000001u, 0xE0060000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* logp の一部の成分。 */
static const DWORD m_logp_w[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0x80080002u, 0x80000000u, /* logp */
    3, 0x02000001u, 0xE0080000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* logp の一部の成分。 */
static const DWORD m_logp_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0x80070002u, 0x80000000u, /* logp */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* a0 の一部への mova。 */
static const DWORD mova_partial[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200002Eu, 0xB0060000u, 0xA0E40001u, /* mova a0.yz, c1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x4 の一部の成分。 */
static const DWORD m_m4x4_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* m4x4 */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x3 の一部の成分。 */
static const DWORD m_m4x3_xy[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000015u, 0x80030002u, 0x80E40000u, 0xA0E40000u, /* m4x3 */
    3, 0x02000001u, 0xE0030000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x4 の一部の成分。 */
static const DWORD m_m3x4_xyz[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000016u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* m3x4 */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x3 の一部の成分。 */
static const DWORD m_m3x3_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000017u, 0x80010002u, 0x80E40000u, 0xA0E40000u, /* m3x3 */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x2 の一部の成分。 */
static const DWORD m_m3x2_x[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000018u, 0x80010002u, 0x80E40000u, 0xA0E40000u, /* m3x2 */
    3, 0x02000001u, 0xE0010000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp3 を出力へ直接書く。 */
static const DWORD o_dp3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0xE00F0000u, 0x80E40000u, 0x80E40001u, /* dp3 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq を出力へ直接書く。 */
static const DWORD o_rsq[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0xE00F0000u, 0x80000000u, /* rsq */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm を出力へ直接書く。 */
static const DWORD o_nrm[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0xE00F0000u, 0x80E40000u, /* nrm */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ一時レジスタと定数の mad。 */
static const DWORD mad_two_same[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x800F0002u, 0x80E40000u, 0x80E40000u, 0xA0E40000u, /* op 0x04 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq の元が一つの成分でない。 */
static const DWORD scalar_rsq_mixed[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x800F0002u, 0x80E40000u, /* op 0x07 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp の元が一つの成分でない。 */
static const DWORD scalar_exp_mixed[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x800F0002u, 0x80E40000u, /* op 0x0E */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の二つ目の元が一つの成分でない。 */
static const DWORD scalar_pow_mixed[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0002u, 0x80000000u, 0x80E40001u, /* op 0x20 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の書く先が指数の元。 */
static const DWORD pow_same_source[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0001u, 0x80000000u, 0x80000001u, /* op 0x20 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs の書く先が元。 */
static const DWORD crs_same[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80070000u, 0x80E40000u, 0x80E40001u, /* op 0x21 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x4 の書く先が元。 */
static const DWORD m4x4_same[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0x800F0000u, 0x80E40000u, 0xA0E40000u, /* op 0x14 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の書く先が元。 */
static const DWORD lrp_same[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x800F0000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* op 0x12 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* nrm の書く先が元。 */
static const DWORD nrm_same[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x800F0000u, 0x80E40000u, /* op 0x24 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sincos の書く先が元。 */
static const DWORD sincos_same[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000025u, 0x80030000u, 0x80000000u, /* op 0x25 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 標本の宣言の後の texldl。 */
static const DWORD texldl_late_free[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x0300005Fu, 0x800F0000u, 0x90E40000u, 0xA0E40800u, /* texldl r0, v0, s0 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mov を出力へ直接書く。 */
static const DWORD out_mov[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rcp を出力へ直接書く。 */
static const DWORD out_rcp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0xE00F0000u, 0x80000000u, /* rcp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rsq を出力へ直接書く。 */
static const DWORD out_rsq[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0xE00F0000u, 0x80000000u, /* rsq */
    1, 0x0000FFFFu, /* end */
    0,
};
/* min を出力へ直接書く。 */
static const DWORD out_min[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0xE00F0000u, 0x80E40000u, 0x80E40001u, /* min */
    1, 0x0000FFFFu, /* end */
    0,
};
/* max を出力へ直接書く。 */
static const DWORD out_max[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0xE00F0000u, 0x80E40000u, 0x80E40001u, /* max */
    1, 0x0000FFFFu, /* end */
    0,
};
/* slt を出力へ直接書く。 */
static const DWORD out_slt[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0xE00F0000u, 0x80E40000u, 0x80E40001u, /* slt */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sge を出力へ直接書く。 */
static const DWORD out_sge[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0xE00F0000u, 0x80E40000u, 0x80E40001u, /* sge */
    1, 0x0000FFFFu, /* end */
    0,
};
/* exp を出力へ直接書く。 */
static const DWORD out_exp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0xE00F0000u, 0x80000000u, /* exp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* log を出力へ直接書く。 */
static const DWORD out_log[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0xE00F0000u, 0x80000000u, /* log */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lit を出力へ直接書く。 */
static const DWORD out_lit[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0xE00F0000u, 0x80E40000u, /* lit */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dst を出力へ直接書く。 */
static const DWORD out_dst[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0xE00F0000u, 0x80E40000u, 0x80E40001u, /* dst */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sgn を出力へ直接書く。 */
static const DWORD out_sgn[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0xE00F0000u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    1, 0x0000FFFFu, /* end */
    0,
};
/* abs を出力へ直接書く。 */
static const DWORD out_abs[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0xE00F0000u, 0x80E40000u, /* abs */
    1, 0x0000FFFFu, /* end */
    0,
};
/* crs を出力へ直接書く。 */
static const DWORD out_crs[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0xE0070000u, 0x80E40000u, 0x80E40001u, /* crs */
    1, 0x0000FFFFu, /* end */
    0,
};
/* expp を出力へ直接書く。 */
static const DWORD out_expp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0xE00F0000u, 0x80000000u, /* expp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* logp を出力へ直接書く。 */
static const DWORD out_logp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0xE00F0000u, 0x80000000u, /* logp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add を出力へ直接書く。 */
static const DWORD out_add[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0xE00F0000u, 0x80E40000u, 0x80E40001u, /* add */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mad を出力へ直接書く。 */
static const DWORD out_mad[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0xE00F0000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mul を出力へ直接書く。 */
static const DWORD out_mul[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0xE00F0000u, 0x80E40000u, 0x80E40001u, /* mul */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dp4 を出力へ直接書く。 */
static const DWORD out_dp4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0xE00F0000u, 0x80E40000u, 0x80E40001u, /* dp4 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp を出力へ直接書く。 */
static const DWORD out_lrp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0xE00F0000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    1, 0x0000FFFFu, /* end */
    0,
};
/* frc を出力へ直接書く。 */
static const DWORD out_frc[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0xE00F0000u, 0x80E40000u, /* frc */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x4 を出力へ直接書く。 */
static const DWORD out_m4x4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0xE00F0000u, 0x80E40000u, 0xA0E40000u, /* m4x4 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m4x3 を出力へ直接書く。 */
static const DWORD out_m4x3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000015u, 0xE0070000u, 0x80E40000u, 0xA0E40000u, /* m4x3 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x4 を出力へ直接書く。 */
static const DWORD out_m3x4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000016u, 0xE00F0000u, 0x80E40000u, 0xA0E40000u, /* m3x4 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x3 を出力へ直接書く。 */
static const DWORD out_m3x3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000017u, 0xE0070000u, 0x80E40000u, 0xA0E40000u, /* m3x3 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* m3x2 を出力へ直接書く。 */
static const DWORD out_m3x2[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000018u, 0xE0030000u, 0x80E40000u, 0xA0E40000u, /* m3x2 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow を出力へ直接書く。 */
static const DWORD out_pow[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0xE00F0000u, 0x80000000u, 0x80000001u, /* pow */
    1, 0x0000FFFFu, /* end */
    0,
};
/* sincos を出力へ直接書く。 */
static const DWORD out_sincos[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000025u, 0xE0030000u, 0x80000000u, /* sincos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldl を出力へ直接書く。 */
static const DWORD out_texldl[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300005Fu, 0xE00F0000u, 0x80E40000u, 0xA0E40800u, /* texldl */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _sat の出力。 */
static const DWORD out_sat[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE01F0000u, 0x90E40000u, /* mov_sat o0, v0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _pp の書く先。 */
static const DWORD temp_pp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x802F0002u, 0x80E40000u, /* mov_pp r2, r0 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* lrp の書く先が二つ目の元。 */
static const DWORD lrp_second_same[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x800F0001u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* op 0x12 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* pow の書く先が底の元。 */
static const DWORD pow_first_same[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0000u, 0x80000000u, 0x80000001u, /* op 0x20 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入力の使い道の番号 15。 */
static const DWORD dcl_texcoord_last[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x800F0005u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD long_add[] = {
    4, 0x03000002u, 0x800F0002u, 0xA0E40000u, 0x90E40000u, /* op 0x02 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD long_over[] = {
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD long_far[] = {
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD long_32767[] = {
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD long_32768[] = {
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD fill_head[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    0,
};
static const DWORD fill_body[] = {
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    0,
};
typedef struct {
    const char *name;
    DWORD times;
    const DWORD *tail;
} SM3LONG;

static const SM3LONG LONG_SHADERS[] = {
    {"long_add", 511, long_add},
    {"long_over", 512, long_over},
    {"long_far", 1000, long_far},
    {"long_32767", 32767, long_32767},
    {"long_32768", 32768, long_32768},
};
#define LONG_COUNT (sizeof LONG_SHADERS / sizeof LONG_SHADERS[0])
typedef struct {
    const char *name;
    const DWORD *code;
} SM3SHADER;

static const SM3SHADER SHADERS[] = {
    {"basic", basic},
    {"no_output_dcl", no_output_dcl},
    {"no_position", no_position},
    {"position_partial", position_partial},
    {"position_mask", position_mask},
    {"opos", opos},
    {"od", od},
    {"output_undeclared", output_undeclared},
    {"output_unwritten", output_unwritten},
    {"output_partly", output_partly},
    {"output_wider", output_wider},
    {"semantic_twice", semantic_twice},
    {"register_split", register_split},
    {"register_overlap", register_overlap},
    {"input_undeclared", input_undeclared},
    {"input_semantic_twice", input_semantic_twice},
    {"input_register_twice", input_register_twice},
    {"input_last", input_last},
    {"input_range", input_range},
    {"output_last", output_last},
    {"output_range", output_range},
    {"dcl_late", dcl_late},
    {"psize_x", psize_x},
    {"psize_full", psize_full},
    {"fog", fog},
    {"depth", depth},
    {"temp_last", temp_last},
    {"temp_range", temp_range},
    {"const_last", const_last},
    {"const_range", const_range},
    {"mova", mova},
    {"sincos", sincos},
    {"texldl", texldl},
    {"sampler_undeclared", sampler_undeclared},
    {"sampler_last", sampler_last},
    {"sampler_range", sampler_range},
    {"op_add", op_add},
    {"op_sub", op_sub},
    {"op_mad", op_mad},
    {"op_mul", op_mul},
    {"op_rcp", op_rcp},
    {"op_rsq", op_rsq},
    {"op_dp3", op_dp3},
    {"op_dp4", op_dp4},
    {"op_min", op_min},
    {"op_max", op_max},
    {"op_slt", op_slt},
    {"op_sge", op_sge},
    {"op_exp", op_exp},
    {"op_log", op_log},
    {"op_lit", op_lit},
    {"op_dst", op_dst},
    {"op_lrp", op_lrp},
    {"op_frc", op_frc},
    {"op_m4x4", op_m4x4},
    {"op_m4x3", op_m4x3},
    {"op_m3x4", op_m3x4},
    {"op_m3x3", op_m3x3},
    {"op_m3x2", op_m3x2},
    {"op_pow", op_pow},
    {"op_crs", op_crs},
    {"op_sgn", op_sgn},
    {"op_abs", op_abs},
    {"op_nrm", op_nrm},
    {"op_expp", op_expp},
    {"op_logp", op_logp},
    {"frc_full", frc_full},
    {"two_constants", two_constants},
    {"three_constants", three_constants},
    {"two_inputs", two_inputs},
    {"scalar_mixed", scalar_mixed},
    {"unwritten_temp", unwritten_temp},
    {"saturate", saturate},
    {"source_abs", source_abs},
    {"source_negabs", source_negabs},
    {"relative_a0_unwritten", relative_a0_unwritten},
    {"mova_float", mova_float},
    {"usage_blendweight", usage_blendweight},
    {"usage_blendindices", usage_blendindices},
    {"usage_normal", usage_normal},
    {"usage_tangent", usage_tangent},
    {"usage_binormal", usage_binormal},
    {"usage_color", usage_color},
    {"input_partial", input_partial},
    {"input_partial_over", input_partial_over},
    {"output_two_writes", output_two_writes},
    {"negate3", negate3},
    {"mova_relative", mova_relative},
    {"texld3", texld3},
    {"sampler_cube", sampler_cube},
    {"sampler_volume", sampler_volume},
    {"psize_replicate", psize_replicate},
    {"m_mov_x", m_mov_x},
    {"m_mov_yz", m_mov_yz},
    {"m_mov_w", m_mov_w},
    {"m_mov_xyz", m_mov_xyz},
    {"m_add_x", m_add_x},
    {"m_add_yz", m_add_yz},
    {"m_add_w", m_add_w},
    {"m_add_xyz", m_add_xyz},
    {"m_mul_x", m_mul_x},
    {"m_mul_yz", m_mul_yz},
    {"m_mul_w", m_mul_w},
    {"m_mul_xyz", m_mul_xyz},
    {"m_mad_x", m_mad_x},
    {"m_mad_yz", m_mad_yz},
    {"m_mad_w", m_mad_w},
    {"m_mad_xyz", m_mad_xyz},
    {"m_dp3_x", m_dp3_x},
    {"m_dp3_yz", m_dp3_yz},
    {"m_dp3_w", m_dp3_w},
    {"m_dp3_xyz", m_dp3_xyz},
    {"m_dp4_x", m_dp4_x},
    {"m_dp4_yz", m_dp4_yz},
    {"m_dp4_w", m_dp4_w},
    {"m_dp4_xyz", m_dp4_xyz},
    {"m_lrp_x", m_lrp_x},
    {"m_lrp_yz", m_lrp_yz},
    {"m_lrp_w", m_lrp_w},
    {"m_lrp_xyz", m_lrp_xyz},
    {"m_pow_x", m_pow_x},
    {"m_pow_yz", m_pow_yz},
    {"m_pow_w", m_pow_w},
    {"m_pow_xyz", m_pow_xyz},
    {"m_frc_x", m_frc_x},
    {"m_frc_yz", m_frc_yz},
    {"m_frc_w", m_frc_w},
    {"m_frc_xyz", m_frc_xyz},
    {"m_nrm_x", m_nrm_x},
    {"m_nrm_yz", m_nrm_yz},
    {"m_nrm_w", m_nrm_w},
    {"m_nrm_xyz", m_nrm_xyz},
    {"same_constant", same_constant},
    {"relative_and_constant", relative_and_constant},
    {"def_alone", def_alone},
    {"defi_defb", defi_defb},
    {"m_rcp_x", m_rcp_x},
    {"m_rcp_yz", m_rcp_yz},
    {"m_rcp_w", m_rcp_w},
    {"m_rcp_xyz", m_rcp_xyz},
    {"m_rsq_x", m_rsq_x},
    {"m_rsq_yz", m_rsq_yz},
    {"m_rsq_w", m_rsq_w},
    {"m_rsq_xyz", m_rsq_xyz},
    {"m_min_x", m_min_x},
    {"m_min_yz", m_min_yz},
    {"m_min_w", m_min_w},
    {"m_min_xyz", m_min_xyz},
    {"m_max_x", m_max_x},
    {"m_max_yz", m_max_yz},
    {"m_max_w", m_max_w},
    {"m_max_xyz", m_max_xyz},
    {"m_slt_x", m_slt_x},
    {"m_slt_yz", m_slt_yz},
    {"m_slt_w", m_slt_w},
    {"m_slt_xyz", m_slt_xyz},
    {"m_sge_x", m_sge_x},
    {"m_sge_yz", m_sge_yz},
    {"m_sge_w", m_sge_w},
    {"m_sge_xyz", m_sge_xyz},
    {"m_exp_x", m_exp_x},
    {"m_exp_yz", m_exp_yz},
    {"m_exp_w", m_exp_w},
    {"m_exp_xyz", m_exp_xyz},
    {"m_log_x", m_log_x},
    {"m_log_yz", m_log_yz},
    {"m_log_w", m_log_w},
    {"m_log_xyz", m_log_xyz},
    {"m_lit_x", m_lit_x},
    {"m_lit_yz", m_lit_yz},
    {"m_lit_w", m_lit_w},
    {"m_lit_xyz", m_lit_xyz},
    {"m_dst_x", m_dst_x},
    {"m_dst_yz", m_dst_yz},
    {"m_dst_w", m_dst_w},
    {"m_dst_xyz", m_dst_xyz},
    {"m_sgn_x", m_sgn_x},
    {"m_sgn_yz", m_sgn_yz},
    {"m_sgn_w", m_sgn_w},
    {"m_sgn_xyz", m_sgn_xyz},
    {"m_abs_x", m_abs_x},
    {"m_abs_yz", m_abs_yz},
    {"m_abs_w", m_abs_w},
    {"m_abs_xyz", m_abs_xyz},
    {"m_crs_x", m_crs_x},
    {"m_crs_y", m_crs_y},
    {"m_crs_xy", m_crs_xy},
    {"m_crs_z", m_crs_z},
    {"m_expp_x", m_expp_x},
    {"m_expp_yz", m_expp_yz},
    {"m_expp_w", m_expp_w},
    {"m_expp_xyz", m_expp_xyz},
    {"m_logp_x", m_logp_x},
    {"m_logp_yz", m_logp_yz},
    {"m_logp_w", m_logp_w},
    {"m_logp_xyz", m_logp_xyz},
    {"mova_partial", mova_partial},
    {"m_m4x4_xyz", m_m4x4_xyz},
    {"m_m4x3_xy", m_m4x3_xy},
    {"m_m3x4_xyz", m_m3x4_xyz},
    {"m_m3x3_x", m_m3x3_x},
    {"m_m3x2_x", m_m3x2_x},
    {"o_dp3", o_dp3},
    {"o_rsq", o_rsq},
    {"o_nrm", o_nrm},
    {"mad_two_same", mad_two_same},
    {"scalar_rsq_mixed", scalar_rsq_mixed},
    {"scalar_exp_mixed", scalar_exp_mixed},
    {"scalar_pow_mixed", scalar_pow_mixed},
    {"pow_same_source", pow_same_source},
    {"crs_same", crs_same},
    {"m4x4_same", m4x4_same},
    {"lrp_same", lrp_same},
    {"nrm_same", nrm_same},
    {"sincos_same", sincos_same},
    {"texldl_late_free", texldl_late_free},
    {"out_mov", out_mov},
    {"out_rcp", out_rcp},
    {"out_rsq", out_rsq},
    {"out_min", out_min},
    {"out_max", out_max},
    {"out_slt", out_slt},
    {"out_sge", out_sge},
    {"out_exp", out_exp},
    {"out_log", out_log},
    {"out_lit", out_lit},
    {"out_dst", out_dst},
    {"out_sgn", out_sgn},
    {"out_abs", out_abs},
    {"out_crs", out_crs},
    {"out_expp", out_expp},
    {"out_logp", out_logp},
    {"out_add", out_add},
    {"out_mad", out_mad},
    {"out_mul", out_mul},
    {"out_dp4", out_dp4},
    {"out_lrp", out_lrp},
    {"out_frc", out_frc},
    {"out_m4x4", out_m4x4},
    {"out_m4x3", out_m4x3},
    {"out_m3x4", out_m3x4},
    {"out_m3x3", out_m3x3},
    {"out_m3x2", out_m3x2},
    {"out_pow", out_pow},
    {"out_sincos", out_sincos},
    {"out_texldl", out_texldl},
    {"out_sat", out_sat},
    {"temp_pp", temp_pp},
    {"lrp_second_same", lrp_second_same},
    {"pow_first_same", pow_first_same},
    {"dcl_texcoord_last", dcl_texcoord_last},
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])
