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
/* loop の中で aL の相対の番地を読む。 */
static const DWORD loop_relative[] = {
    1, 0xFFFE0200u, /* 版 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000001u, 0x00000000u, /* defi i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000001u, 0x800F0000u, 0xA0E42004u, 0xF0E40800u, /* mov r, c[aL+4] */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* defi の無い loop。 */
static const DWORD loop_plain[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の外の aL の相対の番地。 */
static const DWORD loop_outside[] = {
    1, 0xFFFE0200u, /* 版 */
    4, 0x03000001u, 0x800F0000u, 0xA0E42004u, 0xF0E40800u, /* mov r, c[aL+4] */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の後の aL の相対の番地。 */
static const DWORD loop_after[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    4, 0x03000001u, 0x800F0000u, 0xA0E42004u, 0xF0E40800u, /* mov r, c[aL+4] */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の if の中の aL。 */
static const DWORD loop_in_if_relative[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    4, 0x03000001u, 0x800F0000u, 0xA0E42004u, 0xF0E40800u, /* mov r, c[aL+4] */
    1, 0x0000002Bu, /* endif */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop i0, aL。 */
static const DWORD loop_swapped[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40000u, 0xF0E40800u, /* loop i0, aL */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一時レジスタの loop。 */
static const DWORD loop_temp[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0x80E40000u, 0xF0E40000u, /* loop r0, i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* float の定数の loop。 */
static const DWORD loop_constant[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xA0E40000u, /* loop aL, c0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い番号の i16 の loop。 */
static const DWORD loop_range[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40010u, /* loop aL, i16 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二重の loop。 */
static const DWORD loop_nested[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40001u, /* loop aL, i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の loop。 */
static const DWORD loop_in_rep[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Du, /* endloop */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の rep。 */
static const DWORD rep_in_loop[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x00000027u, /* endrep */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の無い endloop。 */
static const DWORD endloop_unopened[] = {
    1, 0xFFFE0200u, /* 版 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep を endloop で閉じる。 */
static const DWORD endloop_rep[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop を endrep で閉じる。 */
static const DWORD endrep_loop[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* endloop の無い loop。 */
static const DWORD loop_unclosed[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中で開いた if を外で閉じる。 */
static const DWORD loop_cross_if[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000001Du, /* endloop */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の if と else。 */
static const DWORD if_in_loop[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼び出しと戻り。 */
static const DWORD call_basic[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ先の二度の呼び出し。 */
static const DWORD call_twice[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の無い本体の後の label。 */
static const DWORD call_no_main_ret[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* label の無い呼び出し。 */
static const DWORD call_undefined[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼ばない label。 */
static const DWORD label_unused[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の無い label。 */
static const DWORD label_no_ret[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二度の label。 */
static const DWORD label_twice[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* label の前に ret の無い、呼ばない列。 */
static const DWORD label_no_main[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼んだ先からの呼び出し。 */
static const DWORD call_nested[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41001u, /* label l1 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 前の label への呼び出し。 */
static const DWORD call_backward[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41001u, /* label l1 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 自分の呼び出し。 */
static const DWORD call_self[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz。 */
static const DWORD callnz[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40800u, /* callnz l, b0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz !b0。 */
static const DWORD callnz_not[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xEDE40800u, /* callnz l0, !b0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz -b0。 */
static const DWORD callnz_negate[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xE1E40800u, /* callnz l0, -b0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz c0。 */
static const DWORD callnz_constant[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xA0E40000u, /* callnz l0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz b0.x。 */
static const DWORD callnz_swizzle[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xE0000800u, /* callnz l0, b0.x */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz b16。 */
static const DWORD callnz_range[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40810u, /* callnz l0, b16 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の呼び出し。 */
static const DWORD call_in_loop[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中の呼び出し。 */
static const DWORD call_in_if[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中から loop を持つ先を呼ぶ。 */
static const DWORD loop_call_loop[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼んだ先の aL の相対の番地。 */
static const DWORD call_aL[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    4, 0x03000001u, 0x800F0000u, 0xA0E42004u, 0xF0E40800u, /* mov r, c[aL+4] */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 本体の終わりの ret だけ。 */
static const DWORD ret_alone[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二度の ret。 */
static const DWORD ret_twice[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中の ret。 */
static const DWORD ret_in_if[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000001Cu, /* ret */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の後の label でない命令。 */
static const DWORD after_ret[] = {
    1, 0xFFFE0200u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中の label。 */
static const DWORD label_in_if[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* label の番号 l16。 */
static const DWORD label_range[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E41010u, /* call l16 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41010u, /* label l16 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* label の番号 l15。 */
static const DWORD label_last[] = {
    1, 0xFFFE0200u, /* 版 */
    2, 0x01000019u, 0xA0E4100Fu, /* call l15 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E4100Fu, /* label l15 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ps_2_0 の呼び出し。 */
static const DWORD call_ps20[] = {
    1, 0xFFFF0200u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ps_2_0 の loop。 */
static const DWORD loop_ps20[] = {
    1, 0xFFFF0200u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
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
static const DWORD cost_loop[] = {
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_call[] = {
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_callnz[] = {
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40800u, /* callnz l, b0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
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
    {"if_depth16", if_depth16},
    {"if_depth17", if_depth17},
    {"loop_relative", loop_relative},
    {"loop_plain", loop_plain},
    {"loop_outside", loop_outside},
    {"loop_after", loop_after},
    {"loop_in_if_relative", loop_in_if_relative},
    {"loop_swapped", loop_swapped},
    {"loop_temp", loop_temp},
    {"loop_constant", loop_constant},
    {"loop_range", loop_range},
    {"loop_nested", loop_nested},
    {"loop_in_rep", loop_in_rep},
    {"rep_in_loop", rep_in_loop},
    {"endloop_unopened", endloop_unopened},
    {"endloop_rep", endloop_rep},
    {"endrep_loop", endrep_loop},
    {"loop_unclosed", loop_unclosed},
    {"loop_cross_if", loop_cross_if},
    {"if_in_loop", if_in_loop},
    {"call_basic", call_basic},
    {"call_twice", call_twice},
    {"call_no_main_ret", call_no_main_ret},
    {"call_undefined", call_undefined},
    {"label_unused", label_unused},
    {"label_no_ret", label_no_ret},
    {"label_twice", label_twice},
    {"label_no_main", label_no_main},
    {"call_nested", call_nested},
    {"call_backward", call_backward},
    {"call_self", call_self},
    {"callnz", callnz},
    {"callnz_not", callnz_not},
    {"callnz_negate", callnz_negate},
    {"callnz_constant", callnz_constant},
    {"callnz_swizzle", callnz_swizzle},
    {"callnz_range", callnz_range},
    {"call_in_loop", call_in_loop},
    {"call_in_if", call_in_if},
    {"loop_call_loop", loop_call_loop},
    {"call_aL", call_aL},
    {"ret_alone", ret_alone},
    {"ret_twice", ret_twice},
    {"ret_in_if", ret_in_if},
    {"after_ret", after_ret},
    {"label_in_if", label_in_if},
    {"label_range", label_range},
    {"label_last", label_last},
    {"call_ps20", call_ps20},
    {"loop_ps20", loop_ps20},
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])

static const FLOWSHADER LONG_SHADERS[] = {
    {"cost_if", cost_if},
    {"cost_else", cost_else},
    {"cost_none", cost_none},
    {"cost_loop", cost_loop},
    {"cost_call", cost_call},
    {"cost_callnz", cost_callnz},
};
#define LONG_COUNT (sizeof LONG_SHADERS / sizeof LONG_SHADERS[0])
