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
/* 入力の aL の相対の番地。 */
static const DWORD relative_input[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000001u, 0x800F0002u, 0x90E42000u, 0xF0E40800u, /* mov r2, v[aL] */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 出力の aL の相対の番地。 */
static const DWORD relative_output[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000001u, 0xE00F2000u, 0xF0E40800u, 0x90E40000u, /* mov o[aL], v0 */
    1, 0x0000001Du, /* endloop */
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
/* setp と条件付きの mov。 */
static const DWORD setp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40000u, 0xA0E40001u, /* setp p0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* !p0.x の条件。 */
static const DWORD setp_not[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40000u, 0xA0E40001u, /* setp p0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xBD001000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない p0 の条件。 */
static const DWORD pred_unwritten[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp は二つの定数を読む。 */
static const DWORD setp_two_constants[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40002u, 0xA0E40003u, /* setp p0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if b0。 */
static const DWORD if_bool[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if p0.x。 */
static const DWORD if_pred[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40000u, 0xA0E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0001000u, /* if */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えの無い if p0。 */
static const DWORD if_pred_full[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40000u, 0xA0E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0E41000u, /* if */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt。 */
static const DWORD ifc_gt[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02010029u, 0xA0000000u, 0xA0000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_eq。 */
static const DWORD ifc_eq[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02020029u, 0xA0000000u, 0xA0000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_ge。 */
static const DWORD ifc_ge[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02030029u, 0xA0000000u, 0xA0000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_lt。 */
static const DWORD ifc_lt[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02040029u, 0xA0000000u, 0xA0000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_ne。 */
static const DWORD ifc_ne[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02050029u, 0xA0000000u, 0xA0000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_le。 */
static const DWORD ifc_le[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02060029u, 0xA0000000u, 0xA0000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの成分でない元の if_gt。 */
static const DWORD ifc_mixed[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02010029u, 0xA0E40000u, 0xA0E40001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の break。 */
static const DWORD break_rep[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の break_gt。 */
static const DWORD break_loop[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0201002Du, 0xA0000000u, 0xA0000001u, /* break_cmp */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* breakp p0.x。 */
static const DWORD break_pred[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40000u, 0xA0E40001u, /* setp p0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000060u, 0xB0001000u, /* breakp */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 繰り返しの外の break。 */
static const DWORD break_outside[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    1, 0x0000002Cu, /* break */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の if の中の break。 */
static const DWORD break_in_if[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000002Cu, /* break */
    1, 0x0000002Bu, /* endif */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の loop。 */
static const DWORD loop_depth4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の rep。 */
static const DWORD rep_depth4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の呼び出し。 */
static const DWORD call_depth4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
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
static const DWORD loop_depth5[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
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
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 5 段の rep。 */
static const DWORD rep_depth5[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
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
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 5 段の呼び出し。 */
static const DWORD call_depth5[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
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
static const DWORD if_depth24[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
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
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 25 段の if。 */
static const DWORD if_depth25[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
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
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼び出し。 */
static const DWORD call_basic[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz b0。 */
static const DWORD callnz_bool[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40800u, /* callnz l0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz p0.x。 */
static const DWORD callnz_pred[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40000u, 0xA0E40001u, /* setp p0 */
    3, 0x0200001Au, 0xA0E41000u, 0xB0001000u, /* callnz l0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l16。 */
static const DWORD label_16[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000019u, 0xA0E41010u, /* call l16 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41010u, /* label l16 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l2047。 */
static const DWORD label_2047[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000019u, 0xA0E417FFu, /* call l2047 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E417FFu, /* label l2047 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l2048。 */
static const DWORD label_2048[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000019u, 0xA0E41800u, /* call l2048 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41800u, /* label l2048 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる setp_gt。 */
static const DWORD setp_t_gt[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる if_gt。 */
static const DWORD ifc_t_gt[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる setp_eq。 */
static const DWORD setp_t_eq[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0302005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる if_eq。 */
static const DWORD ifc_t_eq[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02020029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる setp_ge。 */
static const DWORD setp_t_ge[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0303005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる if_ge。 */
static const DWORD ifc_t_ge[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02030029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる setp_lt。 */
static const DWORD setp_t_lt[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0304005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる if_lt。 */
static const DWORD ifc_t_lt[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02040029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる setp_ne。 */
static const DWORD setp_t_ne[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0305005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる if_ne。 */
static const DWORD ifc_t_ne[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02050029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる setp_le。 */
static const DWORD setp_t_le[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0306005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xB0E41000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタを比べる if_le。 */
static const DWORD ifc_t_le[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02060029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* p0 の一部への setp。 */
static const DWORD setp_partial[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB0011000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    4, 0x13000001u, 0xE00F0000u, 0xB0001000u, 0xA0E40000u, /* (p0) mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* p0 でない先の setp。 */
static const DWORD setp_temp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* setp r2 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 定数と一時レジスタの setp。 */
static const DWORD setp_const_temp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0xA0E40000u, /* setp p0, r0, c0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの add。 */
static const DWORD pred_add[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000002u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) op */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m4x4。 */
static const DWORD pred_m4x4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000014u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) op */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの出力だけ。 */
static const DWORD pred_output[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000001u, 0xE00F0000u, 0xB0001000u, 0x90E40000u, /* (p0) op */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの !p0。 */
static const DWORD pred_neg[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000001u, 0xE00F0000u, 0xBDE41000u, 0x90E40000u, /* (p0) op */
    1, 0x0000FFFFu, /* end */
    0,
};
/* p0 の入れ替え。 */
static const DWORD pred_swizzle[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000001u, 0xE00F0000u, 0xB01B1000u, 0x90E40000u, /* (p0) op */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if p0.x。 */
static const DWORD if_t_pred[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    2, 0x01000028u, 0xB0001000u, /* if */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if !p0.w。 */
static const DWORD if_t_notpred[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    2, 0x01000028u, 0xBDFF1000u, /* if */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if p0。 */
static const DWORD if_t_pred_full[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    2, 0x01000028u, 0xB0E41000u, /* if */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt と else。 */
static const DWORD else_t[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の break_gt。 */
static const DWORD breakc_t[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0201002Du, 0x80000000u, 0x80000001u, /* break_cmp */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の break_lt。 */
static const DWORD breakc_rep[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0204002Du, 0x80000000u, 0x80000001u, /* break_cmp */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 繰り返しの外の break_gt。 */
static const DWORD breakc_outside[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0201002Du, 0x80000000u, 0x80000001u, /* break_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の breakp p0.x。 */
static const DWORD breakp_t[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000060u, 0xB0001000u, /* breakp */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 繰り返しの外の breakp。 */
static const DWORD breakp_outside[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    2, 0x01000060u, 0xB0001000u, /* breakp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えの無い breakp。 */
static const DWORD breakp_full[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000060u, 0xB0E41000u, /* breakp */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz p0.x。 */
static const DWORD callnz_t_pred[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    3, 0x0200001Au, 0xA0E41000u, 0xB0001000u, /* callnz l0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz !b0。 */
static const DWORD callnz_not3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Au, 0xA0E41000u, 0xEDE40800u, /* callnz l0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if !b0。 */
static const DWORD if_not3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000028u, 0xEDE40800u, /* if */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* def・defi・defb。 */
static const DWORD defs3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    6, 0x05000051u, 0xA00F0000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000001u, 0x00000000u, /* defi i0 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000001u, /* defb b0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    1, 0x0000002Bu, /* endif */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中の ret。 */
static const DWORD ret_in_if3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000001Cu, /* ret */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二度の ret。 */
static const DWORD ret_twice3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の後の label でない命令。 */
static const DWORD after_ret3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 本体の終わりの ret。 */
static const DWORD ret_alone3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の無い本体の後の label。 */
static const DWORD label_no_main3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼ばない label。 */
static const DWORD label_unused3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* label の無い呼び出し。 */
static const DWORD call_undefined3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の無い label。 */
static const DWORD label_no_ret3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 前の label の呼び出し。 */
static const DWORD call_backward3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41001u, /* label l1 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の外の aL。 */
static const DWORD loop_outside3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    4, 0x03000001u, 0xE00F0000u, 0xA0E42000u, 0xF0E40800u, /* mov o0, c[aL] */
    1, 0x0000FFFFu, /* end */
    0,
};
/* endloop の無い loop。 */
static const DWORD loop_unclosed3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* endif の無い if。 */
static const DWORD if_unclosed3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000028u, 0xE0E40800u, /* if */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の無い endloop。 */
static const DWORD endloop_alone3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い else。 */
static const DWORD else_alone3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い endif。 */
static const DWORD endif_alone3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* i16 の rep。 */
static const DWORD rep_range3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000026u, 0xF0E40010u, /* rep i16 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の呼び出しの先の loop 四段。 */
static const DWORD call_in_loop3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop と rep で五段。 */
static const DWORD loop_rep_depth5[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x00000027u, /* endrep */
    1, 0x0000001Du, /* endloop */
    1, 0x00000027u, /* endrep */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt と if b で 25 段。 */
static const DWORD ifc_depth25[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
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
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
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
/* tessfactor の入力と出力。 */
static const DWORD usage_tessfactor[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000008u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000008u, 0xE00F0001u, /* dcl o1 */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    3, 0x02000001u, 0xE00F0001u, 0x90E40001u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* positiont の入力と出力。 */
static const DWORD usage_positiont[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000009u, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x80000009u, 0xE00F0001u, /* dcl o1 */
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
/* sample の入力と出力。 */
static const DWORD usage_sample[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x8000000Du, 0x900F0001u, /* dcl v1 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Fu, 0x8000000Du, 0xE00F0001u, /* dcl o1 */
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
/* 条件付きの mov。 */
static const DWORD p_mov[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000001u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの add。 */
static const DWORD p_add[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000002u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) add */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mad。 */
static const DWORD p_mad[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    6, 0x15000004u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) mad */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mul。 */
static const DWORD p_mul[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000005u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) mul */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの rcp。 */
static const DWORD p_rcp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000006u, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) rcp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの rsq。 */
static const DWORD p_rsq[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000007u, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) rsq */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp3。 */
static const DWORD p_dp3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000008u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dp3 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp4。 */
static const DWORD p_dp4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000009u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dp4 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの min。 */
static const DWORD p_min[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x1400000Au, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) min */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの max。 */
static const DWORD p_max[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x1400000Bu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) max */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの slt。 */
static const DWORD p_slt[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x1400000Cu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) slt */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sge。 */
static const DWORD p_sge[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x1400000Du, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) sge */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの exp。 */
static const DWORD p_exp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x1300000Eu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) exp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの log。 */
static const DWORD p_log[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x1300000Fu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) log */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの lit。 */
static const DWORD p_lit[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000010u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) lit */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dst。 */
static const DWORD p_dst[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000011u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dst */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの lrp。 */
static const DWORD p_lrp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    6, 0x15000012u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) lrp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの frc。 */
static const DWORD p_frc[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000013u, 0x80030002u, 0xB0E41000u, 0x80E40000u, /* (p0) frc */
    3, 0x02000001u, 0xE0030000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m4x3。 */
static const DWORD p_m4x3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000015u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m4x3 */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m3x4。 */
static const DWORD p_m3x4[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000016u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m3x4 */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m3x3。 */
static const DWORD p_m3x3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000017u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m3x3 */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m3x2。 */
static const DWORD p_m3x2[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000018u, 0x80030002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m3x2 */
    3, 0x02000001u, 0xE0030000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの pow。 */
static const DWORD p_pow[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000020u, 0x800F0002u, 0xB0E41000u, 0x80000000u, 0x80000001u, /* (p0) pow */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの crs。 */
static const DWORD p_crs[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x14000021u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) crs */
    3, 0x02000001u, 0xE0070000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sgn。 */
static const DWORD p_sgn[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    6, 0x15000022u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* (p0) sgn */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの abs。 */
static const DWORD p_abs[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000023u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) abs */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの nrm。 */
static const DWORD p_nrm[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000024u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) nrm */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの expp。 */
static const DWORD p_expp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x1300004Eu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) expp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの logp。 */
static const DWORD p_logp[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x1300004Fu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) logp */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sincos。 */
static const DWORD p_sincos[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x13000025u, 0x80030002u, 0xB0E41000u, 0x80000000u, /* (p0) sincos */
    3, 0x02000001u, 0xE0030000u, 0x80E40002u, /* mov */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mova。 */
static const DWORD p_mova[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    4, 0x1300002Eu, 0xB00F0000u, 0xB0E41000u, 0x80E40000u, /* (p0) mova */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの texldl。 */
static const DWORD p_texldl[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0, r0, r1 */
    5, 0x1400005Fu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40800u, /* (p0) texldl */
    3, 0x02000001u, 0xE00F0000u, 0x80E40002u, /* mov */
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
/* 一時レジスタの一つの成分でない if_gt。 */
static const DWORD ifc_t_mixed[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80E40000u, 0x80000001u, /* if_cmp */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの成分でない break_gt。 */
static const DWORD breakc_t_mixed[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0201002Du, 0x80E40000u, 0x80000001u, /* break_cmp */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep を endloop で閉じる。 */
static const DWORD rep_endloop3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop を endrep で閉じる。 */
static const DWORD loop_endrep3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼んだ先の aL。 */
static const DWORD call_aL3[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    4, 0x03000001u, 0xE00F0000u, 0xA0E42000u, 0xF0E40800u, /* mov o0, c[aL] */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 24 段の if_gt。 */
static const DWORD ifc_only24[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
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
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 25 段の if_gt。 */
static const DWORD ifc_only25[] = {
    1, 0xFFFE0300u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0xE00F0000u, /* dcl o0 */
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
    3, 0x02000001u, 0xE00F0000u, 0xA0E40000u, /* mov o0, c0 */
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
    {"relative_input", relative_input},
    {"relative_output", relative_output},
    {"relative_a0_unwritten", relative_a0_unwritten},
    {"mova_float", mova_float},
    {"setp", setp},
    {"setp_not", setp_not},
    {"pred_unwritten", pred_unwritten},
    {"setp_two_constants", setp_two_constants},
    {"if_bool", if_bool},
    {"if_pred", if_pred},
    {"if_pred_full", if_pred_full},
    {"ifc_gt", ifc_gt},
    {"ifc_eq", ifc_eq},
    {"ifc_ge", ifc_ge},
    {"ifc_lt", ifc_lt},
    {"ifc_ne", ifc_ne},
    {"ifc_le", ifc_le},
    {"ifc_mixed", ifc_mixed},
    {"break_rep", break_rep},
    {"break_loop", break_loop},
    {"break_pred", break_pred},
    {"break_outside", break_outside},
    {"break_in_if", break_in_if},
    {"loop_depth4", loop_depth4},
    {"rep_depth4", rep_depth4},
    {"call_depth4", call_depth4},
    {"loop_depth5", loop_depth5},
    {"rep_depth5", rep_depth5},
    {"call_depth5", call_depth5},
    {"if_depth24", if_depth24},
    {"if_depth25", if_depth25},
    {"call_basic", call_basic},
    {"callnz_bool", callnz_bool},
    {"callnz_pred", callnz_pred},
    {"label_16", label_16},
    {"label_2047", label_2047},
    {"label_2048", label_2048},
    {"setp_t_gt", setp_t_gt},
    {"ifc_t_gt", ifc_t_gt},
    {"setp_t_eq", setp_t_eq},
    {"ifc_t_eq", ifc_t_eq},
    {"setp_t_ge", setp_t_ge},
    {"ifc_t_ge", ifc_t_ge},
    {"setp_t_lt", setp_t_lt},
    {"ifc_t_lt", ifc_t_lt},
    {"setp_t_ne", setp_t_ne},
    {"ifc_t_ne", ifc_t_ne},
    {"setp_t_le", setp_t_le},
    {"ifc_t_le", ifc_t_le},
    {"setp_partial", setp_partial},
    {"setp_temp", setp_temp},
    {"setp_const_temp", setp_const_temp},
    {"pred_add", pred_add},
    {"pred_m4x4", pred_m4x4},
    {"pred_output", pred_output},
    {"pred_neg", pred_neg},
    {"pred_swizzle", pred_swizzle},
    {"if_t_pred", if_t_pred},
    {"if_t_notpred", if_t_notpred},
    {"if_t_pred_full", if_t_pred_full},
    {"else_t", else_t},
    {"breakc_t", breakc_t},
    {"breakc_rep", breakc_rep},
    {"breakc_outside", breakc_outside},
    {"breakp_t", breakp_t},
    {"breakp_outside", breakp_outside},
    {"breakp_full", breakp_full},
    {"callnz_t_pred", callnz_t_pred},
    {"callnz_not3", callnz_not3},
    {"if_not3", if_not3},
    {"defs3", defs3},
    {"ret_in_if3", ret_in_if3},
    {"ret_twice3", ret_twice3},
    {"after_ret3", after_ret3},
    {"ret_alone3", ret_alone3},
    {"label_no_main3", label_no_main3},
    {"label_unused3", label_unused3},
    {"call_undefined3", call_undefined3},
    {"label_no_ret3", label_no_ret3},
    {"call_backward3", call_backward3},
    {"loop_outside3", loop_outside3},
    {"loop_unclosed3", loop_unclosed3},
    {"if_unclosed3", if_unclosed3},
    {"endloop_alone3", endloop_alone3},
    {"else_alone3", else_alone3},
    {"endif_alone3", endif_alone3},
    {"rep_range3", rep_range3},
    {"call_in_loop3", call_in_loop3},
    {"loop_rep_depth5", loop_rep_depth5},
    {"ifc_depth25", ifc_depth25},
    {"usage_blendweight", usage_blendweight},
    {"usage_blendindices", usage_blendindices},
    {"usage_normal", usage_normal},
    {"usage_tangent", usage_tangent},
    {"usage_binormal", usage_binormal},
    {"usage_tessfactor", usage_tessfactor},
    {"usage_positiont", usage_positiont},
    {"usage_color", usage_color},
    {"usage_sample", usage_sample},
    {"input_partial", input_partial},
    {"input_partial_over", input_partial_over},
    {"output_two_writes", output_two_writes},
    {"negate3", negate3},
    {"mova_relative", mova_relative},
    {"texld3", texld3},
    {"sampler_cube", sampler_cube},
    {"sampler_volume", sampler_volume},
    {"psize_replicate", psize_replicate},
    {"p_mov", p_mov},
    {"p_add", p_add},
    {"p_mad", p_mad},
    {"p_mul", p_mul},
    {"p_rcp", p_rcp},
    {"p_rsq", p_rsq},
    {"p_dp3", p_dp3},
    {"p_dp4", p_dp4},
    {"p_min", p_min},
    {"p_max", p_max},
    {"p_slt", p_slt},
    {"p_sge", p_sge},
    {"p_exp", p_exp},
    {"p_log", p_log},
    {"p_lit", p_lit},
    {"p_dst", p_dst},
    {"p_lrp", p_lrp},
    {"p_frc", p_frc},
    {"p_m4x3", p_m4x3},
    {"p_m3x4", p_m3x4},
    {"p_m3x3", p_m3x3},
    {"p_m3x2", p_m3x2},
    {"p_pow", p_pow},
    {"p_crs", p_crs},
    {"p_sgn", p_sgn},
    {"p_abs", p_abs},
    {"p_nrm", p_nrm},
    {"p_expp", p_expp},
    {"p_logp", p_logp},
    {"p_sincos", p_sincos},
    {"p_mova", p_mova},
    {"p_texldl", p_texldl},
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
    {"ifc_t_mixed", ifc_t_mixed},
    {"breakc_t_mixed", breakc_t_mixed},
    {"rep_endloop3", rep_endloop3},
    {"loop_endrep3", loop_endrep3},
    {"call_aL3", call_aL3},
    {"ifc_only24", ifc_only24},
    {"ifc_only25", ifc_only25},
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])
