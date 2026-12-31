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
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])
