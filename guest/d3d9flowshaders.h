/* [`d3d9flow.c`] の渡す、分岐の命令の列 (並びは d3d9check.h と同じ)。 */
/* 両方の枝で書いた r0 を出す。 */
static const DWORD if_else[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* else の無い if。 */
static const DWORD if_plain[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40001u, /* mov oPos, c1 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中だけで書いた r1 を後で読む。 */
static const DWORD if_only[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中だけで oPos を書く。 */
static const DWORD if_output[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 中身の無い if と else。 */
static const DWORD if_empty[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Au, /* else */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ子の if。 */
static const DWORD if_nested[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40801u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い番号の真偽の定数 b16。 */
static const DWORD if_range[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40810u, /* if b */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 最後の番号 b15。 */
static const DWORD if_last[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E4080Fu, /* if b */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* !b0。 */
static const DWORD if_not[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xEDE40800u, /* if !b0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* -b0。 */
static const DWORD if_negate[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE1E40800u, /* if -b0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* b0.x。 */
static const DWORD if_swizzle[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0000800u, /* if b0.x */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* float の定数の if。 */
static const DWORD if_constant[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xA0E40000u, /* if c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 整数の定数の if。 */
static const DWORD if_integer[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xF0E40000u, /* if i0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い else。 */
static const DWORD else_unopened[] = {
    1, 0xFFFE0200u, /* 版 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二つの else。 */
static const DWORD else_twice[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Au, /* else */
    1, 0x0000002Au, /* else */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い endif。 */
static const DWORD endif_unopened[] = {
    1, 0xFFFE0200u, /* 版 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* endif の無い if。 */
static const DWORD if_unclosed[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* endif の無い else。 */
static const DWORD else_unclosed[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中の rep。 */
static const DWORD rep_in_if[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x00000027u, /* endrep */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の if。 */
static const DWORD if_in_rep[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000002Bu, /* endif */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中で開いた if を外で閉じる。 */
static const DWORD rep_cross_if[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x00000027u, /* endrep */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中で開いた rep を外で閉じる。 */
static const DWORD if_cross_rep[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Bu, /* endif */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の、外の if の else。 */
static const DWORD else_in_rep[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Au, /* else */
    1, 0x00000027u, /* endrep */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* defb の後の if。 */
static const DWORD defb_if[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000001u, /* defb */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ番号の defb。 */
static const DWORD defb_twice[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000001u, /* defb */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000000u, /* defb */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の後の defb。 */
static const DWORD defb_late[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000001u, /* defb */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い番号の defb。 */
static const DWORD defb_range[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200002Fu, 0xE00F0810u, 0x00000001u, /* defb */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 0 と 1 の外の defb の値。 */
static const DWORD defb_value[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000005u, /* defb */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ps_2_0 の if。 */
static const DWORD if_ps20[] = {
    1, 0xFFFF0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vs_1_1 の if。 */
static const DWORD if_vs11[] = {
    1, 0xFFFE0101u, /* 版 */
    2, 0x00000028u, 0xE0E40800u, /* if b0 */
    1, 0x0000002Bu, /* endif */
    3, 0x00000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 16 段の入れ子。 */
static const DWORD if_depth16[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 17 段の入れ子。 */
static const DWORD if_depth17[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40800u, /* if b */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 256 個の mov の後に続けて、命令の枠を超えさせる。報告の文の枠の数から、各命令の枠が分かる。 */
static const DWORD fill_head[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    0,
};
static const DWORD fill_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    0,
};
static const DWORD cost_if[] = {
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_else[] = {
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Au, /* else */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_none[] = {
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
typedef struct {
    const char *name;
    const DWORD *code;
} FLOWSHADER;

static const FLOWSHADER SHADERS[] = {
    {"if_else", if_else},
    {"if_plain", if_plain},
    {"if_only", if_only},
    {"if_output", if_output},
    {"if_empty", if_empty},
    {"if_nested", if_nested},
    {"if_range", if_range},
    {"if_last", if_last},
    {"if_not", if_not},
    {"if_negate", if_negate},
    {"if_swizzle", if_swizzle},
    {"if_constant", if_constant},
    {"if_integer", if_integer},
    {"else_unopened", else_unopened},
    {"else_twice", else_twice},
    {"endif_unopened", endif_unopened},
    {"if_unclosed", if_unclosed},
    {"else_unclosed", else_unclosed},
    {"rep_in_if", rep_in_if},
    {"if_in_rep", if_in_rep},
    {"rep_cross_if", rep_cross_if},
    {"if_cross_rep", if_cross_rep},
    {"else_in_rep", else_in_rep},
    {"defb_if", defb_if},
    {"defb_twice", defb_twice},
    {"defb_late", defb_late},
    {"defb_range", defb_range},
    {"defb_value", defb_value},
    {"if_ps20", if_ps20},
    {"if_vs11", if_vs11},
    {"if_depth16", if_depth16},
    {"if_depth17", if_depth17},
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])

static const FLOWSHADER LONG_SHADERS[] = {
    {"cost_if", cost_if},
    {"cost_else", cost_else},
    {"cost_none", cost_none},
};
#define LONG_COUNT (sizeof LONG_SHADERS / sizeof LONG_SHADERS[0])
