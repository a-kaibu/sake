/* [`d3d9sm2x.c`] の渡す、2.x のシェーダーの命令の列。 */
/* setp_gt。 */
static const DWORD vx_setp_gt[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt。 */
static const DWORD vx_ifc_gt[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_eq。 */
static const DWORD vx_setp_eq[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0302005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_eq。 */
static const DWORD vx_ifc_eq[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02020029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_ge。 */
static const DWORD vx_setp_ge[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0303005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_ge。 */
static const DWORD vx_ifc_ge[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02030029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_lt。 */
static const DWORD vx_setp_lt[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0304005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_lt。 */
static const DWORD vx_ifc_lt[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02040029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_ne。 */
static const DWORD vx_setp_ne[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0305005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_ne。 */
static const DWORD vx_ifc_ne[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02050029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_le。 */
static const DWORD vx_setp_le[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0306005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_le。 */
static const DWORD vx_ifc_le[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02060029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mov。 */
static const DWORD vx_pred_mov[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000001u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* !p0.x。 */
static const DWORD vx_pred_neg[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000001u, 0x800F0002u, 0xBD001000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 述語の入れ替えが違う。 */
static const DWORD vx_pred_bad_swizzle[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000001u, 0x800F0002u, 0xB01B1000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない p0。 */
static const DWORD vx_pred_unwritten[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x13000001u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp の書く先が r0。 */
static const DWORD vx_setp_temp_dest[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0x800F0000u, 0x80E40000u, 0x80E40001u, /* setp r0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp は二つの定数を読む。 */
static const DWORD vx_setp_two_constants[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40002u, 0xA0E40003u, /* setp p0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if b0。 */
static const DWORD vx_if_bool[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if p0.x。 */
static const DWORD vx_if_pred[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0001000u, /* if */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えの無い if p0。 */
static const DWORD vx_if_pred_full[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0E41000u, /* if */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの成分でない元の if_gt。 */
static const DWORD vx_ifc_mixed[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80E40000u, 0x80E40001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の break。 */
static const DWORD vx_break_rep[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の break_gt。 */
static const DWORD vx_break_gt[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0201002Du, 0x80000000u, 0x80000001u, /* break_cmp */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* breakp p0.x。 */
static const DWORD vx_break_pred[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000060u, 0xB0001000u, /* breakp */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えの無い breakp。 */
static const DWORD vx_breakp_full[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000060u, 0xB0E41000u, /* breakp */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 繰り返しの外の break。 */
static const DWORD vx_break_outside[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x0000002Cu, /* break */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の break。 */
static const DWORD vx_break_loop[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000002Cu, /* break */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 1 段の loop。 */
static const DWORD vx_loop_depth1[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 1 段の rep。 */
static const DWORD vx_rep_depth1[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 1 段の呼び出し。 */
static const DWORD vx_call_depth1[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 2 段の loop。 */
static const DWORD vx_loop_depth2[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 2 段の rep。 */
static const DWORD vx_rep_depth2[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 2 段の呼び出し。 */
static const DWORD vx_call_depth2[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41001u, /* label l1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の loop。 */
static const DWORD vx_loop_depth4[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の rep。 */
static const DWORD vx_rep_depth4[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の呼び出し。 */
static const DWORD vx_call_depth4[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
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
static const DWORD vx_loop_depth5[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 5 段の rep。 */
static const DWORD vx_rep_depth5[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 5 段の呼び出し。 */
static const DWORD vx_call_depth5[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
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
/* 16 段の if。 */
static const DWORD vx_if_depth16[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 16 段の if_gt。 */
static const DWORD vx_ifc_depth16[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 17 段の if。 */
static const DWORD vx_if_depth17[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 17 段の if_gt。 */
static const DWORD vx_ifc_depth17[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 24 段の if。 */
static const DWORD vx_if_depth24[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 24 段の if_gt。 */
static const DWORD vx_ifc_depth24[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 25 段の if。 */
static const DWORD vx_if_depth25[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 25 段の if_gt。 */
static const DWORD vx_ifc_depth25[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 静的な 24 段と動的な 1 段。 */
static const DWORD vx_mixed_depth[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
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
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼び出し。 */
static const DWORD vx_call_basic[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz b0。 */
static const DWORD vx_callnz_bool[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40800u, /* callnz l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz p0.x。 */
static const DWORD vx_callnz_pred[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x0200001Au, 0xA0E41000u, 0xB0001000u, /* callnz l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l15。 */
static const DWORD vx_label_15[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E4100Fu, /* call l15 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E4100Fu, /* label l15 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l16。 */
static const DWORD vx_label_16[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41010u, /* call l16 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41010u, /* label l16 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l2047。 */
static const DWORD vx_label_2047[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E417FFu, /* call l2047 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E417FFu, /* label l2047 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l2048。 */
static const DWORD vx_label_2048[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41800u, /* call l2048 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41800u, /* label l2048 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中の ret。 */
static const DWORD vx_ret_in_if[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000001Cu, /* ret */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の後の命令。 */
static const DWORD vx_after_ret[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret だけ。 */
static const DWORD vx_ret_alone[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の後でない label。 */
static const DWORD vx_label_no_ret_before[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼ばない label。 */
static const DWORD vx_label_unused[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い label の呼び出し。 */
static const DWORD vx_call_undefined[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の無い呼び出し先。 */
static const DWORD vx_label_no_ret[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 後ろ向きの呼び出し。 */
static const DWORD vx_call_backward[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の呼び出し。 */
static const DWORD vx_call_in_loop[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 閉じない loop。 */
static const DWORD vx_loop_unclosed[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 閉じない rep。 */
static const DWORD vx_rep_unclosed[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 閉じない if。 */
static const DWORD vx_if_unclosed[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の無い endloop。 */
static const DWORD vx_endloop_alone[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の無い endrep。 */
static const DWORD vx_endrep_alone[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い else。 */
static const DWORD vx_else_alone[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二度の else。 */
static const DWORD vx_else_twice[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000002Au, /* else */
    1, 0x0000002Au, /* else */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い endif。 */
static const DWORD vx_endif_alone[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* i16。 */
static const DWORD vx_rep_range[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40010u, /* rep i16 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep を endloop で閉じる。 */
static const DWORD vx_rep_endloop[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop を endrep で閉じる。 */
static const DWORD vx_loop_endrep[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if を endrep で閉じる。 */
static const DWORD vx_if_endrep[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep を endif で閉じる。 */
static const DWORD vx_rep_endif[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の後の def。 */
static const DWORD vx_def_late[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    6, 0x05000051u, 0xA00F0005u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c5 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* defi と defb。 */
static const DWORD vx_defs[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r12。 */
static const DWORD vx_temp_12[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F000Cu, 0x80E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x80E4000Cu, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r31。 */
static const DWORD vx_temp_31[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F001Fu, 0x80E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x80E4001Fu, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r32。 */
static const DWORD vx_temp_32[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0020u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない一時レジスタ。 */
static const DWORD vx_unwritten_temp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x80E40005u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 絶対値の元。 */
static const DWORD vx_source_abs[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x8BE40000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 符号を逆にした絶対値の元。 */
static const DWORD vx_source_negabs[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x8CE40000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 勝手な入れ替え。 */
static const DWORD vx_source_swizzle[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x801B0000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x804E0000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの add。 */
static const DWORD vx_p_add[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000002u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) add */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い add。 */
static const DWORD vx_n_add[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* add */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sub。 */
static const DWORD vx_p_sub[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000003u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) sub */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い sub。 */
static const DWORD vx_n_sub[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000003u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* sub */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mad。 */
static const DWORD vx_p_mad[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000004u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) mad */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い mad。 */
static const DWORD vx_n_mad[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mul。 */
static const DWORD vx_p_mul[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000005u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) mul */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い mul。 */
static const DWORD vx_n_mul[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* mul */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの rcp。 */
static const DWORD vx_p_rcp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000006u, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) rcp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い rcp。 */
static const DWORD vx_n_rcp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x800F0002u, 0x80000000u, /* rcp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの rsq。 */
static const DWORD vx_p_rsq[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000007u, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) rsq */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い rsq。 */
static const DWORD vx_n_rsq[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x800F0002u, 0x80000000u, /* rsq */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp3。 */
static const DWORD vx_p_dp3[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000008u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dp3 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い dp3。 */
static const DWORD vx_n_dp3[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dp3 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp4。 */
static const DWORD vx_p_dp4[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000009u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dp4 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い dp4。 */
static const DWORD vx_n_dp4[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dp4 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの min。 */
static const DWORD vx_p_min[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Au, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) min */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い min。 */
static const DWORD vx_n_min[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* min */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの max。 */
static const DWORD vx_p_max[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Bu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) max */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い max。 */
static const DWORD vx_n_max[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* max */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの slt。 */
static const DWORD vx_p_slt[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Cu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) slt */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い slt。 */
static const DWORD vx_n_slt[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* slt */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sge。 */
static const DWORD vx_p_sge[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Du, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) sge */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い sge。 */
static const DWORD vx_n_sge[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* sge */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの exp。 */
static const DWORD vx_p_exp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300000Eu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) exp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い exp。 */
static const DWORD vx_n_exp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x800F0002u, 0x80000000u, /* exp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの log。 */
static const DWORD vx_p_log[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300000Fu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) log */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い log。 */
static const DWORD vx_n_log[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x800F0002u, 0x80000000u, /* log */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの lit。 */
static const DWORD vx_p_lit[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000010u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) lit */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い lit。 */
static const DWORD vx_n_lit[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0x800F0002u, 0x80E40000u, /* lit */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dst。 */
static const DWORD vx_p_dst[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000011u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dst */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い dst。 */
static const DWORD vx_n_dst[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dst */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの lrp。 */
static const DWORD vx_p_lrp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000012u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) lrp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い lrp。 */
static const DWORD vx_n_lrp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの frc。 */
static const DWORD vx_p_frc[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000013u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) frc */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い frc。 */
static const DWORD vx_n_frc[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x800F0002u, 0x80E40000u, /* frc */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m4x4。 */
static const DWORD vx_p_m4x4[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000014u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m4x4 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い m4x4。 */
static const DWORD vx_n_m4x4[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0x800F0002u, 0x80E40000u, 0xA0E40000u, /* m4x4 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m3x3。 */
static const DWORD vx_p_m3x3[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000017u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m3x3 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い m3x3。 */
static const DWORD vx_n_m3x3[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000017u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* m3x3 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの pow。 */
static const DWORD vx_p_pow[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000020u, 0x800F0002u, 0xB0E41000u, 0x80000000u, 0x80000001u, /* (p0) pow */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い pow。 */
static const DWORD vx_n_pow[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0002u, 0x80000000u, 0x80000001u, /* pow */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの crs。 */
static const DWORD vx_p_crs[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000021u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) crs */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い crs。 */
static const DWORD vx_n_crs[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80070002u, 0x80E40000u, 0x80E40001u, /* crs */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sgn。 */
static const DWORD vx_p_sgn[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000022u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* (p0) sgn */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い sgn。 */
static const DWORD vx_n_sgn[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0x800F0002u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの abs。 */
static const DWORD vx_p_abs[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000023u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) abs */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い abs。 */
static const DWORD vx_n_abs[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0x800F0002u, 0x80E40000u, /* abs */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの nrm。 */
static const DWORD vx_p_nrm[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000024u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) nrm */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い nrm。 */
static const DWORD vx_n_nrm[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x800F0002u, 0x80E40000u, /* nrm */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sincos。 */
static const DWORD vx_p_sincos[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000025u, 0x80030002u, 0xB0E41000u, 0x80000000u, /* (p0) sincos */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い sincos。 */
static const DWORD vx_n_sincos[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000025u, 0x80030002u, 0x80000000u, /* sincos */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mova。 */
static const DWORD vx_p_mova[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300002Eu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) mova */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い mova。 */
static const DWORD vx_n_mova[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200002Eu, 0x800F0002u, 0x80E40000u, /* mova */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの expp。 */
static const DWORD vx_p_expp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300004Eu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) expp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い expp。 */
static const DWORD vx_n_expp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0x800F0002u, 0x80000000u, /* expp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの logp。 */
static const DWORD vx_p_logp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300004Fu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) logp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い logp。 */
static const DWORD vx_n_logp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0x800F0002u, 0x80000000u, /* logp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの cnd。 */
static const DWORD vx_p_cnd[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000050u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) cnd */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い cnd。 */
static const DWORD vx_n_cnd[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000050u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* cnd */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの cmp。 */
static const DWORD vx_p_cmp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000058u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) cmp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い cmp。 */
static const DWORD vx_n_cmp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000058u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* cmp */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp2add。 */
static const DWORD vx_p_dp2add[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x1500005Au, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0x80000000u, /* (p0) dp2add */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い dp2add。 */
static const DWORD vx_n_dp2add[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x0400005Au, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0x80000000u, /* dp2add */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* c255。 */
static const DWORD vx_const_255[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0xA0E400FFu, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* c256。 */
static const DWORD vx_const_256[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0xA0E40100u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の c[aL]。 */
static const DWORD vx_relative_loop[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000001u, 0x800F0002u, 0xA0E42000u, 0xF0E40800u, /* mov r2, c[aL] */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の外の c[aL]。 */
static const DWORD vx_relative_outside[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000001u, 0x800F0002u, 0xA0E42000u, 0xF0E40800u, /* mov r2, c[aL] */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* aL を読む。 */
static const DWORD vx_al_source[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0x800F0002u, 0xF0E40800u, /* mov */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsx。 */
static const DWORD vx_dsx[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200005Bu, 0x800F0002u, 0x80E40000u, /* dsx */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldl。 */
static const DWORD vx_texldl[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    4, 0x0300005Fu, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texldl */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texkill。 */
static const DWORD vx_texkill[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000041u, 0x800F0000u, /* texkill */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* mova と c[a0.x]。 */
static const DWORD vx_a0_mova[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200002Eu, 0xB0010000u, 0x80E40000u, /* mova */
    4, 0x03000001u, 0x800F0002u, 0xA0E42000u, 0xB0000000u, /* mov r2, c[a0.x] */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二つの定数。 */
static const DWORD vx_two_constants[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0002u, 0xA0E40000u, 0xA0E40001u, /* add */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 定数二つの if_gt。 */
static const DWORD vx_ifc_constants[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0xA0000000u, 0xA0000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oFog と oPts。 */
static const DWORD vx_odepth_mask[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0xC00F0001u, 0x80000000u, /* mov */
    3, 0x02000001u, 0xC00F0002u, 0x80000000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oT0 と oD0。 */
static const DWORD vx_ot[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x02000001u, 0x800F0000u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0xE00F0000u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0xD00F0000u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_gt。 */
static const DWORD px_setp_gt[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt。 */
static const DWORD px_ifc_gt[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_eq。 */
static const DWORD px_setp_eq[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0302005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_eq。 */
static const DWORD px_ifc_eq[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02020029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_ge。 */
static const DWORD px_setp_ge[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0303005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_ge。 */
static const DWORD px_ifc_ge[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02030029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_lt。 */
static const DWORD px_setp_lt[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0304005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_lt。 */
static const DWORD px_ifc_lt[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02040029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_ne。 */
static const DWORD px_setp_ne[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0305005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_ne。 */
static const DWORD px_ifc_ne[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02050029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp_le。 */
static const DWORD px_setp_le[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0306005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_le。 */
static const DWORD px_ifc_le[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02060029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mov。 */
static const DWORD px_pred_mov[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000001u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* !p0.x。 */
static const DWORD px_pred_neg[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000001u, 0x800F0002u, 0xBD001000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 述語の入れ替えが違う。 */
static const DWORD px_pred_bad_swizzle[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000001u, 0x800F0002u, 0xB01B1000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない p0。 */
static const DWORD px_pred_unwritten[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x13000001u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp の書く先が r0。 */
static const DWORD px_setp_temp_dest[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0x800F0000u, 0x80E40000u, 0x80E40001u, /* setp r0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* setp は二つの定数を読む。 */
static const DWORD px_setp_two_constants[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0xA0E40002u, 0xA0E40003u, /* setp p0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if b0。 */
static const DWORD px_if_bool[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if p0.x。 */
static const DWORD px_if_pred[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0001000u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えの無い if p0。 */
static const DWORD px_if_pred_full[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0E41000u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの成分でない元の if_gt。 */
static const DWORD px_ifc_mixed[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80E40000u, 0x80E40001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の break。 */
static const DWORD px_break_rep[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の中の break_gt。 */
static const DWORD px_break_gt[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0201002Du, 0x80000000u, 0x80000001u, /* break_cmp */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* breakp p0.x。 */
static const DWORD px_break_pred[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000060u, 0xB0001000u, /* breakp */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えの無い breakp。 */
static const DWORD px_breakp_full[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000060u, 0xB0E41000u, /* breakp */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 繰り返しの外の break。 */
static const DWORD px_break_outside[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x0000002Cu, /* break */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の break。 */
static const DWORD px_break_loop[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000002Cu, /* break */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 1 段の loop。 */
static const DWORD px_loop_depth1[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 1 段の rep。 */
static const DWORD px_rep_depth1[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 1 段の呼び出し。 */
static const DWORD px_call_depth1[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 2 段の loop。 */
static const DWORD px_loop_depth2[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 2 段の rep。 */
static const DWORD px_rep_depth2[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 2 段の呼び出し。 */
static const DWORD px_call_depth2[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41001u, /* label l1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の loop。 */
static const DWORD px_loop_depth4[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の rep。 */
static const DWORD px_rep_depth4[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 4 段の呼び出し。 */
static const DWORD px_call_depth4[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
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
static const DWORD px_loop_depth5[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 5 段の rep。 */
static const DWORD px_rep_depth5[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 5 段の呼び出し。 */
static const DWORD px_call_depth5[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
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
/* 16 段の if。 */
static const DWORD px_if_depth16[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 16 段の if_gt。 */
static const DWORD px_ifc_depth16[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 17 段の if。 */
static const DWORD px_if_depth17[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 17 段の if_gt。 */
static const DWORD px_ifc_depth17[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 24 段の if。 */
static const DWORD px_if_depth24[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 24 段の if_gt。 */
static const DWORD px_ifc_depth24[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 25 段の if。 */
static const DWORD px_if_depth25[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 25 段の if_gt。 */
static const DWORD px_ifc_depth25[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 静的な 24 段と動的な 1 段。 */
static const DWORD px_mixed_depth[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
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
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼び出し。 */
static const DWORD px_call_basic[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz b0。 */
static const DWORD px_callnz_bool[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40800u, /* callnz l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz p0.x。 */
static const DWORD px_callnz_pred[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x0200001Au, 0xA0E41000u, 0xB0001000u, /* callnz l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l15。 */
static const DWORD px_label_15[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E4100Fu, /* call l15 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E4100Fu, /* label l15 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l16。 */
static const DWORD px_label_16[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41010u, /* call l16 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41010u, /* label l16 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l2047。 */
static const DWORD px_label_2047[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E417FFu, /* call l2047 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E417FFu, /* label l2047 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* l2048。 */
static const DWORD px_label_2048[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41800u, /* call l2048 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41800u, /* label l2048 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の中の ret。 */
static const DWORD px_ret_in_if[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000001Cu, /* ret */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の後の命令。 */
static const DWORD px_after_ret[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret だけ。 */
static const DWORD px_ret_alone[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の後でない label。 */
static const DWORD px_label_no_ret_before[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 呼ばない label。 */
static const DWORD px_label_unused[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い label の呼び出し。 */
static const DWORD px_call_undefined[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* ret の無い呼び出し先。 */
static const DWORD px_label_no_ret[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 後ろ向きの呼び出し。 */
static const DWORD px_call_backward[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の呼び出し。 */
static const DWORD px_call_in_loop[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 閉じない loop。 */
static const DWORD px_loop_unclosed[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 閉じない rep。 */
static const DWORD px_rep_unclosed[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 閉じない if。 */
static const DWORD px_if_unclosed[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の無い endloop。 */
static const DWORD px_endloop_alone[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep の無い endrep。 */
static const DWORD px_endrep_alone[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い else。 */
static const DWORD px_else_alone[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二度の else。 */
static const DWORD px_else_twice[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x0000002Au, /* else */
    1, 0x0000002Au, /* else */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if の無い endif。 */
static const DWORD px_endif_alone[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* i16。 */
static const DWORD px_rep_range[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40010u, /* rep i16 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep を endloop で閉じる。 */
static const DWORD px_rep_endloop[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop を endrep で閉じる。 */
static const DWORD px_loop_endrep[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if を endrep で閉じる。 */
static const DWORD px_if_endrep[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* rep を endif で閉じる。 */
static const DWORD px_rep_endif[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の後の def。 */
static const DWORD px_def_late[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    6, 0x05000051u, 0xA00F0005u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c5 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* defi と defb。 */
static const DWORD px_defs[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r12。 */
static const DWORD px_temp_12[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F000Cu, 0x80E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x80E4000Cu, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r31。 */
static const DWORD px_temp_31[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F001Fu, 0x80E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x80E4001Fu, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r32。 */
static const DWORD px_temp_32[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0020u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない一時レジスタ。 */
static const DWORD px_unwritten_temp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x80E40005u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 絶対値の元。 */
static const DWORD px_source_abs[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x8BE40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 符号を逆にした絶対値の元。 */
static const DWORD px_source_negabs[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x8CE40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 勝手な入れ替え。 */
static const DWORD px_source_swizzle[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x801B0000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0x804E0000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの add。 */
static const DWORD px_p_add[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000002u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) add */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い add。 */
static const DWORD px_n_add[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* add */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sub。 */
static const DWORD px_p_sub[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000003u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) sub */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い sub。 */
static const DWORD px_n_sub[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000003u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* sub */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mad。 */
static const DWORD px_p_mad[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000004u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) mad */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い mad。 */
static const DWORD px_n_mad[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000004u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* mad */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mul。 */
static const DWORD px_p_mul[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000005u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) mul */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い mul。 */
static const DWORD px_n_mul[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000005u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* mul */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの rcp。 */
static const DWORD px_p_rcp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000006u, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) rcp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い rcp。 */
static const DWORD px_n_rcp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000006u, 0x800F0002u, 0x80000000u, /* rcp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの rsq。 */
static const DWORD px_p_rsq[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000007u, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) rsq */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い rsq。 */
static const DWORD px_n_rsq[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000007u, 0x800F0002u, 0x80000000u, /* rsq */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp3。 */
static const DWORD px_p_dp3[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000008u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dp3 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い dp3。 */
static const DWORD px_n_dp3[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000008u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dp3 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp4。 */
static const DWORD px_p_dp4[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000009u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dp4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い dp4。 */
static const DWORD px_n_dp4[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000009u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dp4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの min。 */
static const DWORD px_p_min[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Au, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) min */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い min。 */
static const DWORD px_n_min[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Au, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* min */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの max。 */
static const DWORD px_p_max[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Bu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) max */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い max。 */
static const DWORD px_n_max[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Bu, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* max */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの slt。 */
static const DWORD px_p_slt[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Cu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) slt */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い slt。 */
static const DWORD px_n_slt[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Cu, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* slt */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sge。 */
static const DWORD px_p_sge[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x1400000Du, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) sge */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い sge。 */
static const DWORD px_n_sge[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300000Du, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* sge */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの exp。 */
static const DWORD px_p_exp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300000Eu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) exp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い exp。 */
static const DWORD px_n_exp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Eu, 0x800F0002u, 0x80000000u, /* exp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの log。 */
static const DWORD px_p_log[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300000Fu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) log */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い log。 */
static const DWORD px_n_log[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200000Fu, 0x800F0002u, 0x80000000u, /* log */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの lit。 */
static const DWORD px_p_lit[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000010u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) lit */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い lit。 */
static const DWORD px_n_lit[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000010u, 0x800F0002u, 0x80E40000u, /* lit */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dst。 */
static const DWORD px_p_dst[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000011u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) dst */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い dst。 */
static const DWORD px_n_dst[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000011u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* dst */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの lrp。 */
static const DWORD px_p_lrp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000012u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) lrp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い lrp。 */
static const DWORD px_n_lrp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000012u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* lrp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの frc。 */
static const DWORD px_p_frc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000013u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) frc */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い frc。 */
static const DWORD px_n_frc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000013u, 0x800F0002u, 0x80E40000u, /* frc */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m4x4。 */
static const DWORD px_p_m4x4[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000014u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m4x4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い m4x4。 */
static const DWORD px_n_m4x4[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000014u, 0x800F0002u, 0x80E40000u, 0xA0E40000u, /* m4x4 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの m3x3。 */
static const DWORD px_p_m3x3[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000017u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0xA0E40000u, /* (p0) m3x3 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い m3x3。 */
static const DWORD px_n_m3x3[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000017u, 0x80070002u, 0x80E40000u, 0xA0E40000u, /* m3x3 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの pow。 */
static const DWORD px_p_pow[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000020u, 0x800F0002u, 0xB0E41000u, 0x80000000u, 0x80000001u, /* (p0) pow */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い pow。 */
static const DWORD px_n_pow[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000020u, 0x800F0002u, 0x80000000u, 0x80000001u, /* pow */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの crs。 */
static const DWORD px_p_crs[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000021u, 0x80070002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, /* (p0) crs */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い crs。 */
static const DWORD px_n_crs[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000021u, 0x80070002u, 0x80E40000u, 0x80E40001u, /* crs */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sgn。 */
static const DWORD px_p_sgn[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000022u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* (p0) sgn */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い sgn。 */
static const DWORD px_n_sgn[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000022u, 0x800F0002u, 0x80E40000u, 0x80E40003u, 0x80E40004u, /* sgn */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの abs。 */
static const DWORD px_p_abs[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000023u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) abs */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い abs。 */
static const DWORD px_n_abs[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000023u, 0x800F0002u, 0x80E40000u, /* abs */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの nrm。 */
static const DWORD px_p_nrm[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000024u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) nrm */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い nrm。 */
static const DWORD px_n_nrm[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000024u, 0x800F0002u, 0x80E40000u, /* nrm */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの sincos。 */
static const DWORD px_p_sincos[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x13000025u, 0x80030002u, 0xB0E41000u, 0x80000000u, /* (p0) sincos */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い sincos。 */
static const DWORD px_n_sincos[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000025u, 0x80030002u, 0x80000000u, /* sincos */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの mova。 */
static const DWORD px_p_mova[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300002Eu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) mova */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い mova。 */
static const DWORD px_n_mova[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200002Eu, 0x800F0002u, 0x80E40000u, /* mova */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの expp。 */
static const DWORD px_p_expp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300004Eu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) expp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い expp。 */
static const DWORD px_n_expp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Eu, 0x800F0002u, 0x80000000u, /* expp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの logp。 */
static const DWORD px_p_logp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300004Fu, 0x800F0002u, 0xB0E41000u, 0x80000000u, /* (p0) logp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い logp。 */
static const DWORD px_n_logp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200004Fu, 0x800F0002u, 0x80000000u, /* logp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの cnd。 */
static const DWORD px_p_cnd[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000050u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) cnd */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い cnd。 */
static const DWORD px_n_cnd[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000050u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* cnd */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの cmp。 */
static const DWORD px_p_cmp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x15000058u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* (p0) cmp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い cmp。 */
static const DWORD px_n_cmp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x04000058u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0xA0E40000u, /* cmp */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dp2add。 */
static const DWORD px_p_dp2add[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    6, 0x1500005Au, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0x80E40001u, 0x80000000u, /* (p0) dp2add */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件の無い dp2add。 */
static const DWORD px_n_dp2add[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    5, 0x0400005Au, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0x80000000u, /* dp2add */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texld r#。 */
static const DWORD px_texld[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texld t#。 */
static const DWORD px_texld_coordinate[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x800F0002u, 0xB0E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texld v#。 */
static const DWORD px_texld_color[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x800F0002u, 0x90E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texld c#。 */
static const DWORD px_texld_const[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x800F0002u, 0xA0E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えた座標。 */
static const DWORD px_texld_swizzle[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x800F0002u, 0x801B0000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 符号を逆にした座標。 */
static const DWORD px_texld_neg[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x800F0002u, 0x81E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* _sat の texld。 */
static const DWORD px_texld_sat[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x801F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texld の一部の成分。 */
static const DWORD px_texld_mask[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x80030002u, 0x80E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texld で oC0 を書く。 */
static const DWORD px_texld_oc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x800F0800u, 0x80E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えた標本。 */
static const DWORD px_texld_sampler_swizzle[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA01B0800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldp。 */
static const DWORD px_texldp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03010042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texldp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldb。 */
static const DWORD px_texldb[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03020042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texldb */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldl。 */
static const DWORD px_texldl[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0300005Fu, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texldl */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texldd。 */
static const DWORD px_texldd[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    6, 0x0500005Du, 0x800F0002u, 0x80E40000u, 0xA0E40800u, 0x80E40000u, 0x80E40001u, /* texldd */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 標本した値で標本を八回重ねる。 */
static const DWORD px_dependent8[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    4, 0x03000042u, 0x800F0002u, 0x80E40002u, 0xA0E40800u, /* texld */
    4, 0x03000042u, 0x800F0002u, 0x80E40002u, 0xA0E40800u, /* texld */
    4, 0x03000042u, 0x800F0002u, 0x80E40002u, 0xA0E40800u, /* texld */
    4, 0x03000042u, 0x800F0002u, 0x80E40002u, 0xA0E40800u, /* texld */
    4, 0x03000042u, 0x800F0002u, 0x80E40002u, 0xA0E40800u, /* texld */
    4, 0x03000042u, 0x800F0002u, 0x80E40002u, 0xA0E40800u, /* texld */
    4, 0x03000042u, 0x800F0002u, 0x80E40002u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsx。 */
static const DWORD px_dsx[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200005Bu, 0x800F0002u, 0x80E40000u, /* dsx */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsy。 */
static const DWORD px_dsy[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200005Cu, 0x800F0002u, 0x80E40000u, /* dsy */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsx t#。 */
static const DWORD px_dsx_coordinate[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200005Bu, 0x800F0002u, 0xB0E40000u, /* dsx */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsx c#。 */
static const DWORD px_dsx_const[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200005Bu, 0x800F0002u, 0xA0E40000u, /* dsx */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* dsx で oC0 を書く。 */
static const DWORD px_dsx_oc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200005Bu, 0x800F0800u, 0x80E40000u, /* dsx */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texkill r0。 */
static const DWORD px_texkill[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000041u, 0x800F0000u, /* texkill */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texkill t0。 */
static const DWORD px_texkill_t[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000041u, 0xB00F0000u, /* texkill */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texkill v0。 */
static const DWORD px_texkill_v[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000041u, 0x900F0000u, /* texkill */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* texkill の一部。 */
static const DWORD px_texkill_xy[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000041u, 0x80030000u, /* texkill */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 静的な if の中の texld。 */
static const DWORD px_dyn_texld_static_if[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000028u, 0xE0E40800u, /* if */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texld。 */
static const DWORD px_dyn_texld_ifc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の t# の texld。 */
static const DWORD px_dyn_texld_ifc_t[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    4, 0x03000042u, 0x800F0002u, 0xB0E40000u, 0xA0E40800u, /* texld */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if p0.x の中の texld。 */
static const DWORD px_dyn_texld_ifp[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    2, 0x01000028u, 0xB0001000u, /* if */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の後の texld。 */
static const DWORD px_dyn_texld_after_ifc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    1, 0x0000002Bu, /* endif */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texldb。 */
static const DWORD px_dyn_texldb_ifc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    4, 0x03020042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texldp。 */
static const DWORD px_dyn_texldp_ifc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    4, 0x03010042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texldd。 */
static const DWORD px_dyn_texldd_ifc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    6, 0x0500005Du, 0x800F0002u, 0x80E40000u, 0xA0E40800u, 0x80E40000u, 0x80E40001u, /* texld */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texldl。 */
static const DWORD px_dyn_texldl_ifc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    4, 0x0300005Fu, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の dsx。 */
static const DWORD px_dyn_dsx_ifc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    3, 0x0200005Bu, 0x800F0002u, 0x80E40000u, /* dsx */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* if_gt の中の texkill。 */
static const DWORD px_dyn_texkill_ifc[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02010029u, 0x80000000u, 0x80000001u, /* if_cmp */
    2, 0x01000041u, 0x800F0000u, /* texkill */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break の無い rep の中。 */
static const DWORD px_dyn_texld_rep[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break の前の texld。 */
static const DWORD px_dyn_texld_rep_break_after[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break の後の texld。 */
static const DWORD px_dyn_texld_rep_break_before[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Cu, /* break */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* break のある rep の後。 */
static const DWORD px_dyn_texld_after_break_rep[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Cu, /* break */
    1, 0x00000027u, /* endrep */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの texld。 */
static const DWORD px_dyn_p_texld[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000042u, 0x800F0002u, 0xB0E41000u, 0x80E40000u, 0xA0E40800u, /* (p0) texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの t# の texld。 */
static const DWORD px_dyn_p_texld_t[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    5, 0x14000042u, 0x800F0002u, 0xB0E41000u, 0xB0E40000u, 0xA0E40800u, /* (p0) texld */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの dsx。 */
static const DWORD px_dyn_p_dsx[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    4, 0x1300005Bu, 0x800F0002u, 0xB0E41000u, 0x80E40000u, /* (p0) dsx */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 条件付きの texkill。 */
static const DWORD px_dyn_p_texkill[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x12000041u, 0x800F0000u, 0xB0E41000u, /* (p0) texkill */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* callnz p0.x の先の texld。 */
static const DWORD px_dyn_texld_callnz_pred[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x0301005Eu, 0xB00F1000u, 0x80E40000u, 0x80E40001u, /* setp p0 */
    3, 0x0200001Au, 0xA0E41000u, 0xB0001000u, /* callnz l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* call した先の texld。 */
static const DWORD px_dyn_texld_call[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40000u, 0xA0E40800u, /* texld */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
/* c31。 */
static const DWORD px_const_31[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0xA0E4001Fu, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* c32。 */
static const DWORD px_const_32[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0xA0E40020u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* c223。 */
static const DWORD px_const_223[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0002u, 0xA0E400DFu, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二つの定数。 */
static const DWORD px_two_constants[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0002u, 0xA0E40000u, 0xA0E40001u, /* add */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二つの入力。 */
static const DWORD px_two_inputs[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0002u, 0x90E40000u, 0x90E40001u, /* add */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* t# と v#。 */
static const DWORD px_v_and_t[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0002u, 0xB0E40000u, 0x90E40000u, /* add */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* loop の中の c[aL]。 */
static const DWORD px_relative_loop[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000001u, 0x800F0002u, 0xA0E42000u, 0xF0E40800u, /* mov r2, c[aL] */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* aL を読む。 */
static const DWORD px_al_source[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0x800F0002u, 0xF0E40800u, /* mov */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vPos を読む。 */
static const DWORD px_vpos[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Fu, 0x80000000u, 0x90031000u, /* dcl vPos */
    3, 0x02000001u, 0x80030002u, 0x90E41000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vFace の cmp。 */
static const DWORD px_vface[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Fu, 0x80000000u, 0x900F1001u, /* dcl vFace */
    5, 0x04000058u, 0x800F0002u, 0x90E41001u, 0x80E40000u, 0x80E40001u, /* cmp */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 へ定数。 */
static const DWORD px_oc_from_const[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40001u, /* mov oC0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* add で oC0 を書く。 */
static const DWORD px_oc_add[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    4, 0x03000002u, 0x800F0800u, 0x80E40000u, 0x80E40001u, /* add */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 の一部。 */
static const DWORD px_oc_partial[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x80030800u, 0x80E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えた元の oC0。 */
static const DWORD px_oc_swizzle[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0x801B0000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oDepth。 */
static const DWORD px_odepth[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x02000001u, 0x900F0800u, 0x80000000u, /* mov */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の後の dcl。 */
static const DWORD px_dcl_t_late[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0001u, /* dcl t1 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_loop_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000003u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 3,0,0,0 */
    6, 0x05000051u, 0xA00F0001u, 0x3E800000u, 0x00000000u, 0x00000000u, 0x3F800000u, /* def c1, 0.25,0,0,1 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    3, 0x0200001Fu, 0x80000001u, 0x900F0001u, /* dcl_blendweight v1 */
    3, 0x0200001Fu, 0x80000002u, 0x900F0002u, /* dcl_blendindices v2 */
    3, 0x02000001u, 0x800F0000u, 0xA0550001u, /* mov r0, c1.y */
    3, 0x02000001u, 0x80030001u, 0xA0550001u, /* mov r1.xy, c1.y */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0200002Eu, 0xB0080000u, 0x80000001u, /* mova a0.w, r1.x */
    5, 0x04000009u, 0x80010002u, 0x90E40000u, 0xA0E42004u, 0xB0FF0000u, /* dp4 r2.x, v0, c[a0.w+4] */
    5, 0x04000009u, 0x80020002u, 0x90E40000u, 0xA0E42005u, 0xB0FF0000u, /* dp4 r2.y, v0, c[a0.w+5] */
    5, 0x04000004u, 0x80030000u, 0x80E40002u, 0xA0000001u, 0x80E40000u, /* mad r0.xy, r2, c1.x, r0 */
    4, 0x03000002u, 0x80010001u, 0x80000001u, 0xA0FF0001u, /* add r1.x, r1.x, c1.w */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    5, 0x04000012u, 0x800F0003u, 0x80E40000u, 0x90E40000u, 0x80000001u, /* lrp r3, r0, v0, r1.x */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_loop_only_write[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 2,0,0,0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_loop_later_write[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 2,0,0,0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0x800F0002u, 0x80E40001u, /* mov r2, r1 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_loop_constant[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    2, 0x01000026u, 0xF0E40003u, /* rep i3 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_loop_range[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    2, 0x01000026u, 0xF0E40010u, /* rep i16 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_loop_nested[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40001u, /* rep i1 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_loop_unopened[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_loop_unclosed[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_defi_late[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 2,0,0,0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_defi_twice[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 2,0,0,0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000003u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 3,0,0,0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_defi_range[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0010u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i16, 2,0,0,0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_defi_then_def[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0001u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i1, 2,0,0,0 */
    6, 0x05000051u, 0xA00F0000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c0, 0,0,0,0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    6, 0x05000030u, 0xF00F0002u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i2, 2,0,0,0 */
    3, 0x02000001u, 0xC00F0000u, 0x90E40000u, /* mov oPos, v0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_lrp_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40001u, /* mov r1, c1 */
    3, 0x02000001u, 0x800F0002u, 0xA0E40002u, /* mov r2, c2 */
    5, 0x04000012u, 0x800F0003u, 0x80E40000u, 0x80E40001u, 0x80E40002u, /* lrp r3, r0, r1, r2 */
    5, 0x04000012u, 0x800F0001u, 0x80E40000u, 0x80E40001u, 0x80E40002u, /* lrp r1, r0, r1, r2 */
    5, 0x04000012u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0x80E40002u, /* lrp r2, r0, r1, r2 */
    5, 0x04000012u, 0x800F0000u, 0x80E40000u, 0x80E40001u, 0x80E40002u, /* lrp r0, r0, r1, r2 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_saturate_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x02000001u, 0x801F0000u, 0xA0E40000u, /* mov_sat r0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_wide_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    6, 0x05000051u, 0xA00F0000u, 0x3F000000u, 0x3F800000u, 0x41200000u, 0x00000000u, /* def c0, 0.5,1,10,0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0001u, /* dcl t1 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0070003u, /* dcl t3.xyz */
    3, 0x0200001Fu, 0x80000000u, 0xB0010005u, /* dcl t5.x */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0801u, /* dcl_2d s1 */
    4, 0x03000042u, 0x800F0001u, 0xB0E40001u, 0xA0E40801u, /* texld r1, t1, s1 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    5, 0x04000004u, 0x80080000u, 0x80000001u, 0xA0000000u, 0xA0000000u, /* mad r0.w, r1.x, c0.x, c0.x */
    4, 0x03000005u, 0x80080000u, 0x80FF0000u, 0xB0000005u, /* mul r0.w, r0.w, t5.x */
    4, 0x03000002u, 0x80070001u, 0xB0E40003u, 0xA0E40000u, /* add r1.xyz, t3, c0 */
    4, 0x03000005u, 0x80080004u, 0x80FF0000u, 0x80FF0000u, /* mul r4.w, r0.w, r0.w */
    4, 0x03000008u, 0x80010001u, 0xB0E40003u, 0x80E40000u, /* dp3 r1.x, t3, r0 */
    4, 0x0300000Bu, 0x80080000u, 0x80000001u, 0xA0FF0000u, /* max r0.w, r1.x, c0.w */
    4, 0x03000002u, 0x80080001u, 0x81FF0000u, 0xA0550000u, /* add r1.w, -r0.w, c0.y */
    3, 0x02000023u, 0x80080001u, 0x80FF0001u, /* abs r1.w, r1.w */
    4, 0x03000005u, 0x80080001u, 0x80FF0000u, 0x80FF0001u, /* mul r1.w, r0.w, r1.w */
    4, 0x03000008u, 0x80110001u, 0x80E40001u, 0xB0E40003u, /* dp3_sat r1.x, r1, t3 */
    4, 0x03000020u, 0x80080000u, 0x80FF0001u, 0xA0000000u, /* pow r0.w, r1.w, c0.x */
    5, 0x04000004u, 0x80080001u, 0x80000001u, 0x81000001u, 0xA0550000u, /* mad r1.w, r1.x, -r1.x, c0.y */
    4, 0x03000005u, 0x80070001u, 0x80FF0000u, 0xA0E40000u, /* mul r1.xyz, r0.w, c0 */
    4, 0x0300000Bu, 0x80070002u, 0x80E40001u, 0xA0FF0000u, /* max r2.xyz, r1, c0.w */
    4, 0x03000002u, 0x80180005u, 0x80FF0000u, 0x80FF0000u, /* add_sat r5.w, r0.w, r0.w */
    4, 0x0300000Au, 0x80070001u, 0x80E40002u, 0xA0550000u, /* min r1.xyz, r2, c0.y */
    3, 0x0200000Fu, 0x80040002u, 0x80000001u, /* log r2.z, r1.x */
    3, 0x02000006u, 0x80080000u, 0x80FF0000u, /* rcp r0.w, r0.w */
    3, 0x0200000Eu, 0x8008000Au, 0x80FF0000u, /* exp r10.w, r0.w */
    3, 0x02000007u, 0x80080007u, 0x80FF000Au, /* rsq r7.w, r10.w */
    5, 0x04000058u, 0x80010001u, 0x80FF0000u, 0x80FF000Au, 0x80FF0007u, /* cmp r1.x, r0.w, r10.w, r7.w */
    5, 0x04000058u, 0x80070003u, 0xA1000000u, 0x80E40000u, 0x80E40001u, /* cmp r3.xyz, -c0.x, r0, r1 */
    5, 0x04000012u, 0x80070006u, 0x80FF0000u, 0x80E40001u, 0x80AA0002u, /* lrp r6.xyz, r0.w, r1, r2.z */
    3, 0x02000013u, 0x800F0008u, 0x80E40000u, /* frc r8, r0 */
    3, 0x02000024u, 0x80070009u, 0x80E40006u, /* nrm r9.xyz, r6 */
    4, 0x03000021u, 0x8007000Bu, 0x80E40009u, 0x80E40006u, /* crs r11.xyz, r9, r6 */
    4, 0x03000009u, 0x80080006u, 0x80E40008u, 0x80E40000u, /* dp4 r6.w, r8, r0 */
    5, 0x0400005Au, 0x80010007u, 0x80E40008u, 0x80E40000u, 0x80000001u, /* dp2add r7.x, r8, r0, r1.x */
    4, 0x03000003u, 0x800E0007u, 0x80E40008u, 0x80E40000u, /* sub r7.yzw, r8, r0 */
    3, 0x02000001u, 0x80080000u, 0xA0550000u, /* mov r0.w, c0.y */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_swizzle_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0C90000u, /* mov r0, c0.yzxw */
    3, 0x02000001u, 0x800F0000u, 0xA0D20000u, /* mov r0, c0.zxyw */
    3, 0x02000001u, 0x800F0000u, 0xA01B0000u, /* mov r0, c0.wzyx */
    3, 0x02000001u, 0x800F0000u, 0xA0000000u, /* mov r0, c0.x */
    3, 0x02000001u, 0x800F0000u, 0xA0500000u, /* mov r0, c0.xxyy */
    3, 0x02000001u, 0x800F0000u, 0xA0E10000u, /* mov r0, c0.yxzw */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_coordinates_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0001u, /* dcl t1 */
    4, 0x03000002u, 0x800F0000u, 0xB0E40000u, 0xB0E40001u, /* add r0, t0, t1 */
    4, 0x03000002u, 0x800F0000u, 0xB0E40000u, 0xB0E40000u, /* add r0, t0, t0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_constants_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    5, 0x04000004u, 0x800F0000u, 0xA0E40000u, 0xA0E40001u, 0xA0E40001u, /* mad r0, c0, c1, c1 */
    5, 0x04000004u, 0x800F0000u, 0xA0E40000u, 0xA0E40001u, 0xA0E40002u, /* mad r0, c0, c1, c2 */
    5, 0x04000004u, 0x800F0000u, 0xA0E40000u, 0xA0E40000u, 0xA0E40000u, /* mad r0, c0, c0, c0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_scalar_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    3, 0x02000006u, 0x80080000u, 0x80E40001u, /* rcp r0.w, r1 */
    3, 0x02000006u, 0x80070000u, 0x80550001u, /* rcp r0.xyz, r1.y */
    3, 0x02000006u, 0x800F0000u, 0x80000001u, /* rcp r0, r1.x */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_dependent_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_chain_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    4, 0x03000042u, 0x800F0001u, 0x80E40000u, 0xA0E40800u, /* texld r1, r0, s0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40001u, 0xA0E40800u, /* texld r2, r1, s0 */
    4, 0x03000042u, 0x800F0003u, 0x80E40002u, 0xA0E40800u, /* texld r3, r2, s0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40003u, /* mov oC0, r3 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_output_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    4, 0x03000002u, 0x800F0800u, 0x80E40000u, 0xA0E40000u, /* add oC0, r0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_partial_output_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x80070800u, 0xA0E40000u, /* mov oC0.xyz, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_saturate_output_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x801F0800u, 0x80E40000u, /* mov_sat oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_swizzle_output_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x800F0800u, 0x80000000u, /* mov oC0, r0.x */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_read_output_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x02000001u, 0x800F0000u, 0x80E40800u, /* mov r0, oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_same_target_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40001u, /* mov r1, c1 */
    3, 0x02000001u, 0x800F0002u, 0xA0E40002u, /* mov r2, c2 */
    5, 0x04000012u, 0x800F0000u, 0x80E40000u, 0x80E40001u, 0x80E40002u, /* lrp r0, r0, r1, r2 */
    5, 0x04000012u, 0x800F0001u, 0x80E40000u, 0x80E40001u, 0x80E40002u, /* lrp r1, r0, r1, r2 */
    5, 0x04000012u, 0x800F0002u, 0x80E40000u, 0x80E40001u, 0x80E40002u, /* lrp r2, r0, r1, r2 */
    5, 0x04000058u, 0x800F0000u, 0x80E40000u, 0x80E40001u, 0x80E40002u, /* cmp r0, r0, r1, r2 */
    4, 0x03000020u, 0x80080001u, 0x80FF0000u, 0x80FF0001u, /* pow r1.w, r0.w, r1.w */
    4, 0x03000020u, 0x80080001u, 0x80FF0001u, 0x80FF0000u, /* pow r1.w, r1.w, r0.w */
    3, 0x02000024u, 0x80070000u, 0x80E40000u, /* nrm r0.xyz, r0 */
    4, 0x03000021u, 0x80070001u, 0x80E40001u, 0x80E40002u, /* crs r1.xyz, r1, r2 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_masks_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40001u, /* mov r1, c1 */
    3, 0x02000024u, 0x80010002u, 0x80E40000u, /* nrm r2.x, r0 */
    3, 0x02000024u, 0x800F0002u, 0x80E40000u, /* nrm r2.xyzw, r0 */
    4, 0x03000021u, 0x800F0002u, 0x80E40000u, 0x80E40001u, /* crs r2.xyzw, r0, r1 */
    4, 0x03000021u, 0x80010002u, 0x80E40000u, 0x80E40001u, /* crs r2.x, r0, r1 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_undeclared_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0010000u, /* dcl t0.x */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov r0, t0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40001u, /* mov r0, t1 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40801u, /* texld r0, t0, s1 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_registers_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0008u, /* dcl t8 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x02000001u, 0x800F000Cu, 0xA0E40000u, /* mov r12, c0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x800F0800u, 0x80E4000Cu, /* mov oC0, r12 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_color_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    3, 0x0200001Fu, 0x80000000u, 0x90070001u, /* dcl v1.xyz */
    3, 0x0200001Fu, 0x80000000u, 0xB0070000u, /* dcl t0.xyz */
    3, 0x0200001Fu, 0x98000000u, 0xA00F0800u, /* dcl_cube s0 */
    3, 0x0200001Fu, 0xA0000000u, 0xA00F0801u, /* dcl_volume s1 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    4, 0x03000042u, 0x802F0001u, 0xB0E40000u, 0xA0E40801u, /* texld_pp r1, t0, s1 */
    4, 0x03000005u, 0x802F0000u, 0x80E40000u, 0x90E40000u, /* mul_pp r0, r0, v0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_partial_unread_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x80010000u, 0xA0000000u, /* mov r0.x, c0.x */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_unread_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x90070000u, /* dcl_position v0.xyz */
    3, 0x02000001u, 0x80010000u, 0xA0000000u, /* mov r0.x, c0.x */
    3, 0x02000001u, 0x800F0001u, 0x80E40000u, /* mov r1, r0 */
    4, 0x03000002u, 0x80080001u, 0x90FF0000u, 0xA0000000u, /* add r1.w, v0.w, c0.x */
    3, 0x02000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_ports_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    3, 0x0200001Fu, 0x80000003u, 0x900F0001u, /* dcl_normal v1 */
    4, 0x03000002u, 0x800F0000u, 0xA0E40000u, 0xA0E40001u, /* add r0, c0, c1 */
    4, 0x03000002u, 0x800F0000u, 0x90E40000u, 0x90E40001u, /* add r0, v0, v1 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_silent_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_texcoord_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0010u, /* dcl_position v16 */
    3, 0x02000001u, 0xE00F0008u, 0xA0E40000u, /* mov oT8, c0 */
    3, 0x02000001u, 0xD00F0002u, 0xA0E40000u, /* mov oD2, c0 */
    3, 0x02000001u, 0x800F000Cu, 0xA0E40000u, /* mov r12, c0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40100u, /* mov oPos, c256 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_arithmetic_ps20_head[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    6, 0x05000051u, 0xA00F0000u, 0x3F800000u, 0x3F800000u, 0x3F800000u, 0x3F800000u, /* def c0, 1,1,1,1 */
    0,
};
static const DWORD o_sampling_ps20_head[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    0,
};
static const DWORD o_instructions_vs20_head[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    0,
};
static const DWORD o_unwritten_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    3, 0x02000001u, 0x800F0002u, 0x80E40005u, /* mov r2, r5 */
    3, 0x02000001u, 0x800F0000u, 0x90E40001u, /* mov r0, v1 */
    3, 0x02000001u, 0x80030000u, 0x90E40002u, /* mov r0.xy, v2 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos, r2 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_same_target_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40001u, /* mov r1, c1 */
    3, 0x02000001u, 0x800F0002u, 0xA0E40002u, /* mov r2, c2 */
    4, 0x03000020u, 0x80080001u, 0x80FF0000u, 0x80FF0001u, /* pow r1.w, r0.w, r1.w */
    4, 0x03000020u, 0x80080001u, 0x80FF0001u, 0x80FF0000u, /* pow r1.w, r1.w, r0.w */
    3, 0x02000024u, 0x80070000u, 0x80E40000u, /* nrm r0.xyz, r0 */
    3, 0x02000024u, 0x80010003u, 0x80E40001u, /* nrm r3.x, r1 */
    4, 0x03000021u, 0x80070001u, 0x80E40001u, 0x80E40002u, /* crs r1.xyz, r1, r2 */
    4, 0x03000021u, 0x800F0003u, 0x80E40001u, 0x80E40002u, /* crs r3, r1, r2 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_scalar_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    3, 0x02000006u, 0x80080000u, 0x80E40001u, /* rcp r0.w, r1 */
    3, 0x02000007u, 0x80080000u, 0x80E40001u, /* rsq r0.w, r1 */
    3, 0x0200000Eu, 0x80080000u, 0x80E40001u, /* exp r0.w, r1 */
    3, 0x0200000Fu, 0x80080000u, 0x80E40001u, /* log r0.w, r1 */
    4, 0x03000020u, 0x80080000u, 0x80E40001u, 0x80000001u, /* pow r0.w, r1, r1.x */
    4, 0x03000020u, 0x80080000u, 0x80000001u, 0x80E40001u, /* pow r0.w, r1.x, r1 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_late_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    6, 0x05000051u, 0xA00F0000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c0, 0,0,0,0 */
    6, 0x05000051u, 0xA00F0000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c0, 0,0,0,0 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    6, 0x05000051u, 0xA00F0001u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c1, 0,0,0,0 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0001u, /* dcl t1 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0801u, /* dcl_2d s1 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_single_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0070000u, /* dcl t0.xyz */
    3, 0x0200001Fu, 0x80000000u, 0x90070000u, /* dcl v0.xyz */
    3, 0x02000001u, 0x80070000u, 0xA0E40000u, /* mov r0.xyz, c0 */
    3, 0x02000001u, 0x800F0001u, 0x80E40000u, /* mov r1, r0 */
    3, 0x02000001u, 0x800F0001u, 0xB0E40000u, /* mov r1, t0 */
    3, 0x02000001u, 0x800F0001u, 0x90E40000u, /* mov r1, v0 */
    3, 0x02000001u, 0x800F0001u, 0x90E40001u, /* mov r1, v1 */
    3, 0x02000001u, 0x800F0001u, 0x90E40002u, /* mov r1, v2 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_scalars_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    3, 0x02000007u, 0x80080000u, 0x80E40001u, /* rsq r0.w, r1 */
    3, 0x0200000Eu, 0x80080000u, 0x80E40001u, /* exp r0.w, r1 */
    3, 0x0200000Fu, 0x80080000u, 0x80E40001u, /* log r0.w, r1 */
    4, 0x03000020u, 0x80080000u, 0x80E40001u, 0x80000001u, /* pow r0.w, r1, r1.x */
    4, 0x03000020u, 0x80080000u, 0x80000001u, 0x80E40001u, /* pow r0.w, r1.x, r1 */
    4, 0x03000020u, 0x80080000u, 0x80E40001u, 0x80E40001u, /* pow r0.w, r1, r1 */
    3, 0x02000001u, 0x800F0800u, 0x80E40001u, /* mov oC0, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_opcodes_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    4, 0x03000003u, 0x800F0000u, 0x80E40000u, 0x80E40000u, /* sub r0, r0, r0 */
    3, 0x02000010u, 0x800F0000u, 0x80E40000u, /* lit r0, r0 */
    4, 0x03000011u, 0x800F0000u, 0x80E40000u, 0x80E40000u, /* dst r0, r0, r0 */
    4, 0x0300000Cu, 0x800F0000u, 0x80E40000u, 0x80E40000u, /* slt r0, r0, r0 */
    4, 0x0300000Du, 0x800F0000u, 0x80E40000u, 0x80E40000u, /* sge r0, r0, r0 */
    3, 0x0200004Eu, 0x800F0000u, 0x80000000u, /* expp r0, r0.x */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_rewrite_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_rewrite_other_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    4, 0x03000042u, 0x800F0001u, 0x80E40000u, 0xA0E40800u, /* texld r1, r0, s0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40001u, /* mov oC0, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_partial_chain_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    3, 0x02000001u, 0x80030000u, 0xA0E40000u, /* mov r0.xy, c0 */
    4, 0x03000042u, 0x800F0001u, 0x80E40000u, 0xA0E40800u, /* texld r1, r0, s0 */
    3, 0x02000001u, 0x80040000u, 0xA0000000u, /* mov r0.z, c0.x */
    3, 0x02000001u, 0x80030001u, 0xB0E40000u, /* mov r1.xy, t0 */
    4, 0x03000042u, 0x800F0002u, 0x80E40001u, 0xA0E40800u, /* texld r2, r1, s0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40002u, /* mov oC0, r2 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_component_chain_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    3, 0x02000001u, 0x80030001u, 0xB0E40000u, /* mov r1.xy, t0 */
    3, 0x02000001u, 0x80040001u, 0x80000000u, /* mov r1.z, r0.x */
    4, 0x03000042u, 0x800F0002u, 0x80E40001u, 0xA0E40800u, /* texld r2, r1, s0 */
    3, 0x02000001u, 0x80080001u, 0x80000000u, /* mov r1.w, r0.x */
    4, 0x03000042u, 0x800F0003u, 0x80E40001u, 0xA0E40800u, /* texld r3, r1, s0 */
    3, 0x02000001u, 0x80010001u, 0x80000000u, /* mov r1.x, r0.x */
    4, 0x03000042u, 0x800F0004u, 0x80E40001u, 0xA0E40800u, /* texld r4, r1, s0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40004u, /* mov oC0, r4 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_separate_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    4, 0x03000042u, 0x800F0001u, 0xB0E40000u, 0xA0E40800u, /* texld r1, t0, s0 */
    4, 0x03000042u, 0x800F0002u, 0xB0E40000u, 0xA0E40800u, /* texld r2, t0, s0 */
    4, 0x03000042u, 0x800F0003u, 0xB0E40000u, 0xA0E40800u, /* texld r3, t0, s0 */
    4, 0x03000042u, 0x800F0004u, 0xB0E40000u, 0xA0E40800u, /* texld r4, t0, s0 */
    4, 0x03000002u, 0x800F0000u, 0x80E40000u, 0x80E40001u, /* add r0, r0, r1 */
    4, 0x03000002u, 0x800F0000u, 0x80E40000u, 0x80E40002u, /* add r0, r0, r2 */
    4, 0x03000002u, 0x800F0000u, 0x80E40000u, 0x80E40003u, /* add r0, r0, r3 */
    4, 0x03000002u, 0x800F0000u, 0x80E40000u, 0x80E40004u, /* add r0, r0, r4 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_mixed_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0000u, 0x80E40000u, 0xA0E40800u, /* texld r0, r0, s0 */
    4, 0x03000042u, 0x800F0001u, 0xB0E40000u, 0xA0E40800u, /* texld r1, t0, s0 */
    4, 0x03000002u, 0x800F0002u, 0x80E40001u, 0xA0E40000u, /* add r2, r1, c0 */
    4, 0x03000002u, 0x800F0002u, 0x80E40002u, 0x80E40000u, /* add r2, r2, r0 */
    4, 0x03000042u, 0x800F0003u, 0x80E40002u, 0xA0E40800u, /* texld r3, r2, s0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40003u, /* mov oC0, r3 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_twice_ps20[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0010000u, /* dcl t0.x */
    3, 0x0200001Fu, 0x80000000u, 0xB0010001u, /* dcl t1.x */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x02000001u, 0x800F0001u, 0x80E40003u, /* mov r1, r3 */
    3, 0x02000001u, 0x800F0001u, 0x80E40003u, /* mov r1, r3 */
    4, 0x03000042u, 0x800F0002u, 0x80E40004u, 0xA0E40800u, /* texld r2, r4, s0 */
    4, 0x03000042u, 0x800F0002u, 0xB0E40000u, 0xA0E40800u, /* texld r2, t0, s0 */
    3, 0x02000001u, 0x800F0001u, 0xB0E40000u, /* mov r1, t0 */
    3, 0x02000001u, 0x800F0001u, 0xB0E40000u, /* mov r1, t0 */
    3, 0x02000001u, 0x80020001u, 0xB0E40001u, /* mov r1.y, t1 */
    3, 0x02000001u, 0x800F0001u, 0xB0E40001u, /* mov r1, t1 */
    4, 0x03000002u, 0x800F0001u, 0x80E40005u, 0x80E40005u, /* add r1, r5, r5 */
    4, 0x03000002u, 0x800F0001u, 0x80E40006u, 0x80E40007u, /* add r1, r6, r7 */
    4, 0x03000002u, 0x80030001u, 0x80000008u, 0x80550008u, /* add r1.xy, r8.x, r8.y */
    4, 0x03000002u, 0x80030001u, 0xB0000002u, 0xB0550002u, /* add r1.xy, t2.x, t2.y */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_twice_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    3, 0x02000001u, 0x800F0001u, 0x90E40001u, /* mov r1, v1 */
    3, 0x02000001u, 0x800F0001u, 0x90E40001u, /* mov r1, v1 */
    4, 0x03000002u, 0x800F0001u, 0x90E40002u, 0x90E40002u, /* add r1, v2, v2 */
    3, 0x02000001u, 0x80010001u, 0x90E40003u, /* mov r1.x, v3 */
    3, 0x02000001u, 0x800F0001u, 0x90E40003u, /* mov r1, v3 */
    3, 0x02000001u, 0x800F0001u, 0x90E40010u, /* mov r1, v16 */
    3, 0x02000001u, 0x800F0001u, 0x80E4000Cu, /* mov r1, r12 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_late_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    6, 0x05000051u, 0xA00F0000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c0, 0,0,0,0 */
    6, 0x05000051u, 0xA00F0000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c0, 0,0,0,0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    3, 0x0200001Fu, 0x80000003u, 0x900F0000u, /* dcl_normal v0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0001u, /* dcl_position v1 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    6, 0x05000051u, 0xA00F0001u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c1, 0,0,0,0 */
    3, 0x0200001Fu, 0x80000003u, 0x900F0002u, /* dcl_normal v2 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_constant_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40100u, /* mov r0, c256 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_relative_vs20[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    4, 0x03000001u, 0x800F0000u, 0xA0E42001u, 0xB0000000u, /* mov r0, c[a0.x+1] */
    3, 0x0200002Eu, 0xB0010000u, 0xA0000000u, /* mova a0.x, c0.x */
    4, 0x03000001u, 0x800F0000u, 0xA0E42001u, 0xB0550000u, /* mov r0, c[a0.y+1] */
    4, 0x03000001u, 0x800F0000u, 0xA0E4212Cu, 0xB0000000u, /* mov r0, c[a0.x+300] */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD o_fill_ps20_head[] = {
    1, 0xFFFF0201u, /* ps_2_0 */
    6, 0x05000051u, 0xA00F0000u, 0x3F800000u, 0x3F800000u, 0x3F800000u, 0x3F800000u, /* def c0, 1,1,1,1 */
    0,
};
static const DWORD o_fill_vs20_head[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    0,
};
static const DWORD of_if_else[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_plain[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40001u, /* mov oPos, c1 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_only[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_output[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_empty[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Au, /* else */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_nested[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000028u, 0xE0E40801u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000002Bu, /* endif */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_range[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40810u, /* if b */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_last[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E4080Fu, /* if b */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_not[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xEDE40800u, /* if !b0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_negate[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE1E40800u, /* if -b0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_swizzle[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0000800u, /* if b0.x */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_constant[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xA0E40000u, /* if c0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_integer[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xF0E40000u, /* if i0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_else_unopened[] = {
    1, 0xFFFE0201u, /* 版 */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_else_twice[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Au, /* else */
    1, 0x0000002Au, /* else */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_endif_unopened[] = {
    1, 0xFFFE0201u, /* 版 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_unclosed[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_else_unclosed[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Au, /* else */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_rep_in_if[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x00000027u, /* endrep */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_in_rep[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000002Bu, /* endif */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_rep_cross_if[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x00000027u, /* endrep */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_cross_rep[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Bu, /* endif */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_else_in_rep[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000002Au, /* else */
    1, 0x00000027u, /* endrep */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_defb_if[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000001u, /* defb */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_defb_twice[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000001u, /* defb */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000000u, /* defb */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_defb_late[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000001u, /* defb */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_defb_range[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200002Fu, 0xE00F0810u, 0x00000001u, /* defb */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_defb_value[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200002Fu, 0xE00F0800u, 0x00000005u, /* defb */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_ps20[] = {
    1, 0xFFFF0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_depth16[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_if_depth17[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_loop_relative[] = {
    1, 0xFFFE0201u, /* 版 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000001u, 0x00000000u, /* defi i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    4, 0x03000001u, 0x800F0000u, 0xA0E42004u, 0xF0E40800u, /* mov r, c[aL+4] */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_plain[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_outside[] = {
    1, 0xFFFE0201u, /* 版 */
    4, 0x03000001u, 0x800F0000u, 0xA0E42004u, 0xF0E40800u, /* mov r, c[aL+4] */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_after[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    4, 0x03000001u, 0x800F0000u, 0xA0E42004u, 0xF0E40800u, /* mov r, c[aL+4] */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_in_if_relative[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    4, 0x03000001u, 0x800F0000u, 0xA0E42004u, 0xF0E40800u, /* mov r, c[aL+4] */
    1, 0x0000002Bu, /* endif */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_swapped[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40000u, 0xF0E40800u, /* loop i0, aL */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_temp[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0x80E40000u, 0xF0E40000u, /* loop r0, i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_constant[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xA0E40000u, /* loop aL, c0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_range[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40010u, /* loop aL, i16 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_nested[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40001u, /* loop aL, i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Du, /* endloop */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_in_rep[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Du, /* endloop */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_rep_in_loop[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x00000027u, /* endrep */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_endloop_unopened[] = {
    1, 0xFFFE0201u, /* 版 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_endloop_rep[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_endrep_loop[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_unclosed[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_cross_if[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000001Du, /* endloop */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_if_in_loop[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_call_basic[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_call_twice[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_call_no_main_ret[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_call_undefined[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000019u, 0xA0E41001u, /* call l1 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_label_unused[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_label_no_ret[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_label_twice[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_label_no_main[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_call_nested[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_call_backward[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_call_self[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_callnz[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40800u, /* callnz l, b0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_callnz_not[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xEDE40800u, /* callnz l0, !b0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_callnz_negate[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xE1E40800u, /* callnz l0, -b0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_callnz_constant[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xA0E40000u, /* callnz l0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_callnz_swizzle[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xE0000800u, /* callnz l0, b0.x */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_callnz_range[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Au, 0xA0E41000u, 0xE0E40810u, /* callnz l0, b16 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40001u, /* mov r0, c1 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_call_in_loop[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_call_in_if[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_loop_call_loop[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_call_aL[] = {
    1, 0xFFFE0201u, /* 版 */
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
static const DWORD of_ret_alone[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_ret_twice[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_ret_in_if[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    1, 0x0000001Cu, /* ret */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_after_ret[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_label_in_if[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000028u, 0xE0E40800u, /* if b */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000002Bu, /* endif */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_label_range[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000019u, 0xA0E41010u, /* call l16 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41010u, /* label l16 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_label_last[] = {
    1, 0xFFFE0201u, /* 版 */
    2, 0x01000019u, 0xA0E4100Fu, /* call l15 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E4100Fu, /* label l15 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_call_ps20[] = {
    1, 0xFFFF0201u, /* 版 */
    2, 0x01000019u, 0xA0E41000u, /* call l0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000001Cu, /* ret */
    2, 0x0100001Eu, 0xA0E41000u, /* label l0 */
    1, 0x0000001Cu, /* ret */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_loop_ps20[] = {
    1, 0xFFFF0201u, /* 版 */
    3, 0x0200001Bu, 0xF0E40800u, 0xF0E40000u, /* loop aL, i0 */
    1, 0x0000001Du, /* endloop */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD of_fill_head[] = {
    1, 0xFFFE0201u, /* vs_2_0 */
    0,
};
static const DWORD vx_long_254_head[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    0,
};
static const DWORD vx_long_254_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD vx_long_254_tail[] = {
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD vx_long_255_head[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    0,
};
static const DWORD vx_long_255_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD vx_long_255_tail[] = {
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD vx_long_510_head[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    0,
};
static const DWORD vx_long_510_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD vx_long_510_tail[] = {
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD vx_long_511_head[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    0,
};
static const DWORD vx_long_511_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD vx_long_511_tail[] = {
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD vx_long_1000_head[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    0,
};
static const DWORD vx_long_1000_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD vx_long_1000_tail[] = {
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD vx_long_32765_head[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    0,
};
static const DWORD vx_long_32765_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD vx_long_32765_tail[] = {
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD vx_long_32767_head[] = {
    1, 0xFFFE0201u, /* 版 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl v0 */
    0,
};
static const DWORD vx_long_32767_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD vx_long_32767_tail[] = {
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD px_long_95_head[] = {
    1, 0xFFFF0201u, /* 版 */
    0,
};
static const DWORD px_long_95_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD px_long_95_tail[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD px_long_96_head[] = {
    1, 0xFFFF0201u, /* 版 */
    0,
};
static const DWORD px_long_96_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD px_long_96_tail[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD px_long_510_head[] = {
    1, 0xFFFF0201u, /* 版 */
    0,
};
static const DWORD px_long_510_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD px_long_510_tail[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD px_long_511_head[] = {
    1, 0xFFFF0201u, /* 版 */
    0,
};
static const DWORD px_long_511_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD px_long_511_tail[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD px_long_1000_head[] = {
    1, 0xFFFF0201u, /* 版 */
    0,
};
static const DWORD px_long_1000_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD px_long_1000_tail[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD px_long_32767_head[] = {
    1, 0xFFFF0201u, /* 版 */
    0,
};
static const DWORD px_long_32767_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov */
    0,
};
static const DWORD px_long_32767_tail[] = {
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
typedef struct {
    const char *name;
    const DWORD *head;
    const DWORD *body;
    DWORD times;
    const DWORD *tail;
} SM2LONG;

static const SM2LONG LONG_SHADERS[] = {
    {"vx_long_254", vx_long_254_head, vx_long_254_body, 254, vx_long_254_tail},
    {"vx_long_255", vx_long_255_head, vx_long_255_body, 255, vx_long_255_tail},
    {"vx_long_510", vx_long_510_head, vx_long_510_body, 510, vx_long_510_tail},
    {"vx_long_511", vx_long_511_head, vx_long_511_body, 511, vx_long_511_tail},
    {"vx_long_1000", vx_long_1000_head, vx_long_1000_body, 1000, vx_long_1000_tail},
    {"vx_long_32765", vx_long_32765_head, vx_long_32765_body, 32765, vx_long_32765_tail},
    {"vx_long_32767", vx_long_32767_head, vx_long_32767_body, 32767, vx_long_32767_tail},
    {"px_long_95", px_long_95_head, px_long_95_body, 95, px_long_95_tail},
    {"px_long_96", px_long_96_head, px_long_96_body, 96, px_long_96_tail},
    {"px_long_510", px_long_510_head, px_long_510_body, 510, px_long_510_tail},
    {"px_long_511", px_long_511_head, px_long_511_body, 511, px_long_511_tail},
    {"px_long_1000", px_long_1000_head, px_long_1000_body, 1000, px_long_1000_tail},
    {"px_long_32767", px_long_32767_head, px_long_32767_body, 32767, px_long_32767_tail},
};
#define LONG_COUNT (sizeof LONG_SHADERS / sizeof LONG_SHADERS[0])
typedef struct {
    const char *name;
    const DWORD *code;
} SM2SHADER;

static const SM2SHADER SHADERS[] = {
    {"vx_setp_gt", vx_setp_gt},
    {"vx_ifc_gt", vx_ifc_gt},
    {"vx_setp_eq", vx_setp_eq},
    {"vx_ifc_eq", vx_ifc_eq},
    {"vx_setp_ge", vx_setp_ge},
    {"vx_ifc_ge", vx_ifc_ge},
    {"vx_setp_lt", vx_setp_lt},
    {"vx_ifc_lt", vx_ifc_lt},
    {"vx_setp_ne", vx_setp_ne},
    {"vx_ifc_ne", vx_ifc_ne},
    {"vx_setp_le", vx_setp_le},
    {"vx_ifc_le", vx_ifc_le},
    {"vx_pred_mov", vx_pred_mov},
    {"vx_pred_neg", vx_pred_neg},
    {"vx_pred_bad_swizzle", vx_pred_bad_swizzle},
    {"vx_pred_unwritten", vx_pred_unwritten},
    {"vx_setp_temp_dest", vx_setp_temp_dest},
    {"vx_setp_two_constants", vx_setp_two_constants},
    {"vx_if_bool", vx_if_bool},
    {"vx_if_pred", vx_if_pred},
    {"vx_if_pred_full", vx_if_pred_full},
    {"vx_ifc_mixed", vx_ifc_mixed},
    {"vx_break_rep", vx_break_rep},
    {"vx_break_gt", vx_break_gt},
    {"vx_break_pred", vx_break_pred},
    {"vx_breakp_full", vx_breakp_full},
    {"vx_break_outside", vx_break_outside},
    {"vx_break_loop", vx_break_loop},
    {"vx_loop_depth1", vx_loop_depth1},
    {"vx_rep_depth1", vx_rep_depth1},
    {"vx_call_depth1", vx_call_depth1},
    {"vx_loop_depth2", vx_loop_depth2},
    {"vx_rep_depth2", vx_rep_depth2},
    {"vx_call_depth2", vx_call_depth2},
    {"vx_loop_depth4", vx_loop_depth4},
    {"vx_rep_depth4", vx_rep_depth4},
    {"vx_call_depth4", vx_call_depth4},
    {"vx_loop_depth5", vx_loop_depth5},
    {"vx_rep_depth5", vx_rep_depth5},
    {"vx_call_depth5", vx_call_depth5},
    {"vx_if_depth16", vx_if_depth16},
    {"vx_ifc_depth16", vx_ifc_depth16},
    {"vx_if_depth17", vx_if_depth17},
    {"vx_ifc_depth17", vx_ifc_depth17},
    {"vx_if_depth24", vx_if_depth24},
    {"vx_ifc_depth24", vx_ifc_depth24},
    {"vx_if_depth25", vx_if_depth25},
    {"vx_ifc_depth25", vx_ifc_depth25},
    {"vx_mixed_depth", vx_mixed_depth},
    {"vx_call_basic", vx_call_basic},
    {"vx_callnz_bool", vx_callnz_bool},
    {"vx_callnz_pred", vx_callnz_pred},
    {"vx_label_15", vx_label_15},
    {"vx_label_16", vx_label_16},
    {"vx_label_2047", vx_label_2047},
    {"vx_label_2048", vx_label_2048},
    {"vx_ret_in_if", vx_ret_in_if},
    {"vx_after_ret", vx_after_ret},
    {"vx_ret_alone", vx_ret_alone},
    {"vx_label_no_ret_before", vx_label_no_ret_before},
    {"vx_label_unused", vx_label_unused},
    {"vx_call_undefined", vx_call_undefined},
    {"vx_label_no_ret", vx_label_no_ret},
    {"vx_call_backward", vx_call_backward},
    {"vx_call_in_loop", vx_call_in_loop},
    {"vx_loop_unclosed", vx_loop_unclosed},
    {"vx_rep_unclosed", vx_rep_unclosed},
    {"vx_if_unclosed", vx_if_unclosed},
    {"vx_endloop_alone", vx_endloop_alone},
    {"vx_endrep_alone", vx_endrep_alone},
    {"vx_else_alone", vx_else_alone},
    {"vx_else_twice", vx_else_twice},
    {"vx_endif_alone", vx_endif_alone},
    {"vx_rep_range", vx_rep_range},
    {"vx_rep_endloop", vx_rep_endloop},
    {"vx_loop_endrep", vx_loop_endrep},
    {"vx_if_endrep", vx_if_endrep},
    {"vx_rep_endif", vx_rep_endif},
    {"vx_def_late", vx_def_late},
    {"vx_defs", vx_defs},
    {"vx_temp_12", vx_temp_12},
    {"vx_temp_31", vx_temp_31},
    {"vx_temp_32", vx_temp_32},
    {"vx_unwritten_temp", vx_unwritten_temp},
    {"vx_source_abs", vx_source_abs},
    {"vx_source_negabs", vx_source_negabs},
    {"vx_source_swizzle", vx_source_swizzle},
    {"vx_p_add", vx_p_add},
    {"vx_n_add", vx_n_add},
    {"vx_p_sub", vx_p_sub},
    {"vx_n_sub", vx_n_sub},
    {"vx_p_mad", vx_p_mad},
    {"vx_n_mad", vx_n_mad},
    {"vx_p_mul", vx_p_mul},
    {"vx_n_mul", vx_n_mul},
    {"vx_p_rcp", vx_p_rcp},
    {"vx_n_rcp", vx_n_rcp},
    {"vx_p_rsq", vx_p_rsq},
    {"vx_n_rsq", vx_n_rsq},
    {"vx_p_dp3", vx_p_dp3},
    {"vx_n_dp3", vx_n_dp3},
    {"vx_p_dp4", vx_p_dp4},
    {"vx_n_dp4", vx_n_dp4},
    {"vx_p_min", vx_p_min},
    {"vx_n_min", vx_n_min},
    {"vx_p_max", vx_p_max},
    {"vx_n_max", vx_n_max},
    {"vx_p_slt", vx_p_slt},
    {"vx_n_slt", vx_n_slt},
    {"vx_p_sge", vx_p_sge},
    {"vx_n_sge", vx_n_sge},
    {"vx_p_exp", vx_p_exp},
    {"vx_n_exp", vx_n_exp},
    {"vx_p_log", vx_p_log},
    {"vx_n_log", vx_n_log},
    {"vx_p_lit", vx_p_lit},
    {"vx_n_lit", vx_n_lit},
    {"vx_p_dst", vx_p_dst},
    {"vx_n_dst", vx_n_dst},
    {"vx_p_lrp", vx_p_lrp},
    {"vx_n_lrp", vx_n_lrp},
    {"vx_p_frc", vx_p_frc},
    {"vx_n_frc", vx_n_frc},
    {"vx_p_m4x4", vx_p_m4x4},
    {"vx_n_m4x4", vx_n_m4x4},
    {"vx_p_m3x3", vx_p_m3x3},
    {"vx_n_m3x3", vx_n_m3x3},
    {"vx_p_pow", vx_p_pow},
    {"vx_n_pow", vx_n_pow},
    {"vx_p_crs", vx_p_crs},
    {"vx_n_crs", vx_n_crs},
    {"vx_p_sgn", vx_p_sgn},
    {"vx_n_sgn", vx_n_sgn},
    {"vx_p_abs", vx_p_abs},
    {"vx_n_abs", vx_n_abs},
    {"vx_p_nrm", vx_p_nrm},
    {"vx_n_nrm", vx_n_nrm},
    {"vx_p_sincos", vx_p_sincos},
    {"vx_n_sincos", vx_n_sincos},
    {"vx_p_mova", vx_p_mova},
    {"vx_n_mova", vx_n_mova},
    {"vx_p_expp", vx_p_expp},
    {"vx_n_expp", vx_n_expp},
    {"vx_p_logp", vx_p_logp},
    {"vx_n_logp", vx_n_logp},
    {"vx_p_cnd", vx_p_cnd},
    {"vx_n_cnd", vx_n_cnd},
    {"vx_p_cmp", vx_p_cmp},
    {"vx_n_cmp", vx_n_cmp},
    {"vx_p_dp2add", vx_p_dp2add},
    {"vx_n_dp2add", vx_n_dp2add},
    {"vx_const_255", vx_const_255},
    {"vx_const_256", vx_const_256},
    {"vx_relative_loop", vx_relative_loop},
    {"vx_relative_outside", vx_relative_outside},
    {"vx_al_source", vx_al_source},
    {"vx_dsx", vx_dsx},
    {"vx_texldl", vx_texldl},
    {"vx_texkill", vx_texkill},
    {"vx_a0_mova", vx_a0_mova},
    {"vx_two_constants", vx_two_constants},
    {"vx_ifc_constants", vx_ifc_constants},
    {"vx_odepth_mask", vx_odepth_mask},
    {"vx_ot", vx_ot},
    {"px_setp_gt", px_setp_gt},
    {"px_ifc_gt", px_ifc_gt},
    {"px_setp_eq", px_setp_eq},
    {"px_ifc_eq", px_ifc_eq},
    {"px_setp_ge", px_setp_ge},
    {"px_ifc_ge", px_ifc_ge},
    {"px_setp_lt", px_setp_lt},
    {"px_ifc_lt", px_ifc_lt},
    {"px_setp_ne", px_setp_ne},
    {"px_ifc_ne", px_ifc_ne},
    {"px_setp_le", px_setp_le},
    {"px_ifc_le", px_ifc_le},
    {"px_pred_mov", px_pred_mov},
    {"px_pred_neg", px_pred_neg},
    {"px_pred_bad_swizzle", px_pred_bad_swizzle},
    {"px_pred_unwritten", px_pred_unwritten},
    {"px_setp_temp_dest", px_setp_temp_dest},
    {"px_setp_two_constants", px_setp_two_constants},
    {"px_if_bool", px_if_bool},
    {"px_if_pred", px_if_pred},
    {"px_if_pred_full", px_if_pred_full},
    {"px_ifc_mixed", px_ifc_mixed},
    {"px_break_rep", px_break_rep},
    {"px_break_gt", px_break_gt},
    {"px_break_pred", px_break_pred},
    {"px_breakp_full", px_breakp_full},
    {"px_break_outside", px_break_outside},
    {"px_break_loop", px_break_loop},
    {"px_loop_depth1", px_loop_depth1},
    {"px_rep_depth1", px_rep_depth1},
    {"px_call_depth1", px_call_depth1},
    {"px_loop_depth2", px_loop_depth2},
    {"px_rep_depth2", px_rep_depth2},
    {"px_call_depth2", px_call_depth2},
    {"px_loop_depth4", px_loop_depth4},
    {"px_rep_depth4", px_rep_depth4},
    {"px_call_depth4", px_call_depth4},
    {"px_loop_depth5", px_loop_depth5},
    {"px_rep_depth5", px_rep_depth5},
    {"px_call_depth5", px_call_depth5},
    {"px_if_depth16", px_if_depth16},
    {"px_ifc_depth16", px_ifc_depth16},
    {"px_if_depth17", px_if_depth17},
    {"px_ifc_depth17", px_ifc_depth17},
    {"px_if_depth24", px_if_depth24},
    {"px_ifc_depth24", px_ifc_depth24},
    {"px_if_depth25", px_if_depth25},
    {"px_ifc_depth25", px_ifc_depth25},
    {"px_mixed_depth", px_mixed_depth},
    {"px_call_basic", px_call_basic},
    {"px_callnz_bool", px_callnz_bool},
    {"px_callnz_pred", px_callnz_pred},
    {"px_label_15", px_label_15},
    {"px_label_16", px_label_16},
    {"px_label_2047", px_label_2047},
    {"px_label_2048", px_label_2048},
    {"px_ret_in_if", px_ret_in_if},
    {"px_after_ret", px_after_ret},
    {"px_ret_alone", px_ret_alone},
    {"px_label_no_ret_before", px_label_no_ret_before},
    {"px_label_unused", px_label_unused},
    {"px_call_undefined", px_call_undefined},
    {"px_label_no_ret", px_label_no_ret},
    {"px_call_backward", px_call_backward},
    {"px_call_in_loop", px_call_in_loop},
    {"px_loop_unclosed", px_loop_unclosed},
    {"px_rep_unclosed", px_rep_unclosed},
    {"px_if_unclosed", px_if_unclosed},
    {"px_endloop_alone", px_endloop_alone},
    {"px_endrep_alone", px_endrep_alone},
    {"px_else_alone", px_else_alone},
    {"px_else_twice", px_else_twice},
    {"px_endif_alone", px_endif_alone},
    {"px_rep_range", px_rep_range},
    {"px_rep_endloop", px_rep_endloop},
    {"px_loop_endrep", px_loop_endrep},
    {"px_if_endrep", px_if_endrep},
    {"px_rep_endif", px_rep_endif},
    {"px_def_late", px_def_late},
    {"px_defs", px_defs},
    {"px_temp_12", px_temp_12},
    {"px_temp_31", px_temp_31},
    {"px_temp_32", px_temp_32},
    {"px_unwritten_temp", px_unwritten_temp},
    {"px_source_abs", px_source_abs},
    {"px_source_negabs", px_source_negabs},
    {"px_source_swizzle", px_source_swizzle},
    {"px_p_add", px_p_add},
    {"px_n_add", px_n_add},
    {"px_p_sub", px_p_sub},
    {"px_n_sub", px_n_sub},
    {"px_p_mad", px_p_mad},
    {"px_n_mad", px_n_mad},
    {"px_p_mul", px_p_mul},
    {"px_n_mul", px_n_mul},
    {"px_p_rcp", px_p_rcp},
    {"px_n_rcp", px_n_rcp},
    {"px_p_rsq", px_p_rsq},
    {"px_n_rsq", px_n_rsq},
    {"px_p_dp3", px_p_dp3},
    {"px_n_dp3", px_n_dp3},
    {"px_p_dp4", px_p_dp4},
    {"px_n_dp4", px_n_dp4},
    {"px_p_min", px_p_min},
    {"px_n_min", px_n_min},
    {"px_p_max", px_p_max},
    {"px_n_max", px_n_max},
    {"px_p_slt", px_p_slt},
    {"px_n_slt", px_n_slt},
    {"px_p_sge", px_p_sge},
    {"px_n_sge", px_n_sge},
    {"px_p_exp", px_p_exp},
    {"px_n_exp", px_n_exp},
    {"px_p_log", px_p_log},
    {"px_n_log", px_n_log},
    {"px_p_lit", px_p_lit},
    {"px_n_lit", px_n_lit},
    {"px_p_dst", px_p_dst},
    {"px_n_dst", px_n_dst},
    {"px_p_lrp", px_p_lrp},
    {"px_n_lrp", px_n_lrp},
    {"px_p_frc", px_p_frc},
    {"px_n_frc", px_n_frc},
    {"px_p_m4x4", px_p_m4x4},
    {"px_n_m4x4", px_n_m4x4},
    {"px_p_m3x3", px_p_m3x3},
    {"px_n_m3x3", px_n_m3x3},
    {"px_p_pow", px_p_pow},
    {"px_n_pow", px_n_pow},
    {"px_p_crs", px_p_crs},
    {"px_n_crs", px_n_crs},
    {"px_p_sgn", px_p_sgn},
    {"px_n_sgn", px_n_sgn},
    {"px_p_abs", px_p_abs},
    {"px_n_abs", px_n_abs},
    {"px_p_nrm", px_p_nrm},
    {"px_n_nrm", px_n_nrm},
    {"px_p_sincos", px_p_sincos},
    {"px_n_sincos", px_n_sincos},
    {"px_p_mova", px_p_mova},
    {"px_n_mova", px_n_mova},
    {"px_p_expp", px_p_expp},
    {"px_n_expp", px_n_expp},
    {"px_p_logp", px_p_logp},
    {"px_n_logp", px_n_logp},
    {"px_p_cnd", px_p_cnd},
    {"px_n_cnd", px_n_cnd},
    {"px_p_cmp", px_p_cmp},
    {"px_n_cmp", px_n_cmp},
    {"px_p_dp2add", px_p_dp2add},
    {"px_n_dp2add", px_n_dp2add},
    {"px_texld", px_texld},
    {"px_texld_coordinate", px_texld_coordinate},
    {"px_texld_color", px_texld_color},
    {"px_texld_const", px_texld_const},
    {"px_texld_swizzle", px_texld_swizzle},
    {"px_texld_neg", px_texld_neg},
    {"px_texld_sat", px_texld_sat},
    {"px_texld_mask", px_texld_mask},
    {"px_texld_oc", px_texld_oc},
    {"px_texld_sampler_swizzle", px_texld_sampler_swizzle},
    {"px_texldp", px_texldp},
    {"px_texldb", px_texldb},
    {"px_texldl", px_texldl},
    {"px_texldd", px_texldd},
    {"px_dependent8", px_dependent8},
    {"px_dsx", px_dsx},
    {"px_dsy", px_dsy},
    {"px_dsx_coordinate", px_dsx_coordinate},
    {"px_dsx_const", px_dsx_const},
    {"px_dsx_oc", px_dsx_oc},
    {"px_texkill", px_texkill},
    {"px_texkill_t", px_texkill_t},
    {"px_texkill_v", px_texkill_v},
    {"px_texkill_xy", px_texkill_xy},
    {"px_dyn_texld_static_if", px_dyn_texld_static_if},
    {"px_dyn_texld_ifc", px_dyn_texld_ifc},
    {"px_dyn_texld_ifc_t", px_dyn_texld_ifc_t},
    {"px_dyn_texld_ifp", px_dyn_texld_ifp},
    {"px_dyn_texld_after_ifc", px_dyn_texld_after_ifc},
    {"px_dyn_texldb_ifc", px_dyn_texldb_ifc},
    {"px_dyn_texldp_ifc", px_dyn_texldp_ifc},
    {"px_dyn_texldd_ifc", px_dyn_texldd_ifc},
    {"px_dyn_texldl_ifc", px_dyn_texldl_ifc},
    {"px_dyn_dsx_ifc", px_dyn_dsx_ifc},
    {"px_dyn_texkill_ifc", px_dyn_texkill_ifc},
    {"px_dyn_texld_rep", px_dyn_texld_rep},
    {"px_dyn_texld_rep_break_after", px_dyn_texld_rep_break_after},
    {"px_dyn_texld_rep_break_before", px_dyn_texld_rep_break_before},
    {"px_dyn_texld_after_break_rep", px_dyn_texld_after_break_rep},
    {"px_dyn_p_texld", px_dyn_p_texld},
    {"px_dyn_p_texld_t", px_dyn_p_texld_t},
    {"px_dyn_p_dsx", px_dyn_p_dsx},
    {"px_dyn_p_texkill", px_dyn_p_texkill},
    {"px_dyn_texld_callnz_pred", px_dyn_texld_callnz_pred},
    {"px_dyn_texld_call", px_dyn_texld_call},
    {"px_const_31", px_const_31},
    {"px_const_32", px_const_32},
    {"px_const_223", px_const_223},
    {"px_two_constants", px_two_constants},
    {"px_two_inputs", px_two_inputs},
    {"px_v_and_t", px_v_and_t},
    {"px_relative_loop", px_relative_loop},
    {"px_al_source", px_al_source},
    {"px_vpos", px_vpos},
    {"px_vface", px_vface},
    {"px_oc_from_const", px_oc_from_const},
    {"px_oc_add", px_oc_add},
    {"px_oc_partial", px_oc_partial},
    {"px_oc_swizzle", px_oc_swizzle},
    {"px_odepth", px_odepth},
    {"px_dcl_t_late", px_dcl_t_late},
    {"o_loop_vs20", o_loop_vs20},
    {"o_loop_only_write", o_loop_only_write},
    {"o_loop_later_write", o_loop_later_write},
    {"o_loop_constant", o_loop_constant},
    {"o_loop_range", o_loop_range},
    {"o_loop_nested", o_loop_nested},
    {"o_loop_unopened", o_loop_unopened},
    {"o_loop_unclosed", o_loop_unclosed},
    {"o_defi_late", o_defi_late},
    {"o_defi_twice", o_defi_twice},
    {"o_defi_range", o_defi_range},
    {"o_defi_then_def", o_defi_then_def},
    {"o_lrp_vs20", o_lrp_vs20},
    {"o_saturate_vs20", o_saturate_vs20},
    {"o_wide_ps20", o_wide_ps20},
    {"o_swizzle_ps20", o_swizzle_ps20},
    {"o_coordinates_ps20", o_coordinates_ps20},
    {"o_constants_ps20", o_constants_ps20},
    {"o_scalar_ps20", o_scalar_ps20},
    {"o_dependent_ps20", o_dependent_ps20},
    {"o_chain_ps20", o_chain_ps20},
    {"o_output_ps20", o_output_ps20},
    {"o_partial_output_ps20", o_partial_output_ps20},
    {"o_saturate_output_ps20", o_saturate_output_ps20},
    {"o_swizzle_output_ps20", o_swizzle_output_ps20},
    {"o_read_output_ps20", o_read_output_ps20},
    {"o_same_target_ps20", o_same_target_ps20},
    {"o_masks_ps20", o_masks_ps20},
    {"o_undeclared_ps20", o_undeclared_ps20},
    {"o_registers_ps20", o_registers_ps20},
    {"o_color_ps20", o_color_ps20},
    {"o_partial_unread_ps20", o_partial_unread_ps20},
    {"o_unread_vs20", o_unread_vs20},
    {"o_ports_vs20", o_ports_vs20},
    {"o_silent_vs20", o_silent_vs20},
    {"o_texcoord_vs20", o_texcoord_vs20},
    {"o_arithmetic_ps20_head", o_arithmetic_ps20_head},
    {"o_sampling_ps20_head", o_sampling_ps20_head},
    {"o_instructions_vs20_head", o_instructions_vs20_head},
    {"o_unwritten_vs20", o_unwritten_vs20},
    {"o_same_target_vs20", o_same_target_vs20},
    {"o_scalar_vs20", o_scalar_vs20},
    {"o_late_ps20", o_late_ps20},
    {"o_single_ps20", o_single_ps20},
    {"o_scalars_ps20", o_scalars_ps20},
    {"o_opcodes_ps20", o_opcodes_ps20},
    {"o_rewrite_ps20", o_rewrite_ps20},
    {"o_rewrite_other_ps20", o_rewrite_other_ps20},
    {"o_partial_chain_ps20", o_partial_chain_ps20},
    {"o_component_chain_ps20", o_component_chain_ps20},
    {"o_separate_ps20", o_separate_ps20},
    {"o_mixed_ps20", o_mixed_ps20},
    {"o_twice_ps20", o_twice_ps20},
    {"o_twice_vs20", o_twice_vs20},
    {"o_late_vs20", o_late_vs20},
    {"o_constant_vs20", o_constant_vs20},
    {"o_relative_vs20", o_relative_vs20},
    {"o_fill_ps20_head", o_fill_ps20_head},
    {"o_fill_vs20_head", o_fill_vs20_head},
    {"of_if_else", of_if_else},
    {"of_if_plain", of_if_plain},
    {"of_if_only", of_if_only},
    {"of_if_output", of_if_output},
    {"of_if_empty", of_if_empty},
    {"of_if_nested", of_if_nested},
    {"of_if_range", of_if_range},
    {"of_if_last", of_if_last},
    {"of_if_not", of_if_not},
    {"of_if_negate", of_if_negate},
    {"of_if_swizzle", of_if_swizzle},
    {"of_if_constant", of_if_constant},
    {"of_if_integer", of_if_integer},
    {"of_else_unopened", of_else_unopened},
    {"of_else_twice", of_else_twice},
    {"of_endif_unopened", of_endif_unopened},
    {"of_if_unclosed", of_if_unclosed},
    {"of_else_unclosed", of_else_unclosed},
    {"of_rep_in_if", of_rep_in_if},
    {"of_if_in_rep", of_if_in_rep},
    {"of_rep_cross_if", of_rep_cross_if},
    {"of_if_cross_rep", of_if_cross_rep},
    {"of_else_in_rep", of_else_in_rep},
    {"of_defb_if", of_defb_if},
    {"of_defb_twice", of_defb_twice},
    {"of_defb_late", of_defb_late},
    {"of_defb_range", of_defb_range},
    {"of_defb_value", of_defb_value},
    {"of_if_ps20", of_if_ps20},
    {"of_if_depth16", of_if_depth16},
    {"of_if_depth17", of_if_depth17},
    {"of_loop_relative", of_loop_relative},
    {"of_loop_plain", of_loop_plain},
    {"of_loop_outside", of_loop_outside},
    {"of_loop_after", of_loop_after},
    {"of_loop_in_if_relative", of_loop_in_if_relative},
    {"of_loop_swapped", of_loop_swapped},
    {"of_loop_temp", of_loop_temp},
    {"of_loop_constant", of_loop_constant},
    {"of_loop_range", of_loop_range},
    {"of_loop_nested", of_loop_nested},
    {"of_loop_in_rep", of_loop_in_rep},
    {"of_rep_in_loop", of_rep_in_loop},
    {"of_endloop_unopened", of_endloop_unopened},
    {"of_endloop_rep", of_endloop_rep},
    {"of_endrep_loop", of_endrep_loop},
    {"of_loop_unclosed", of_loop_unclosed},
    {"of_loop_cross_if", of_loop_cross_if},
    {"of_if_in_loop", of_if_in_loop},
    {"of_call_basic", of_call_basic},
    {"of_call_twice", of_call_twice},
    {"of_call_no_main_ret", of_call_no_main_ret},
    {"of_call_undefined", of_call_undefined},
    {"of_label_unused", of_label_unused},
    {"of_label_no_ret", of_label_no_ret},
    {"of_label_twice", of_label_twice},
    {"of_label_no_main", of_label_no_main},
    {"of_call_nested", of_call_nested},
    {"of_call_backward", of_call_backward},
    {"of_call_self", of_call_self},
    {"of_callnz", of_callnz},
    {"of_callnz_not", of_callnz_not},
    {"of_callnz_negate", of_callnz_negate},
    {"of_callnz_constant", of_callnz_constant},
    {"of_callnz_swizzle", of_callnz_swizzle},
    {"of_callnz_range", of_callnz_range},
    {"of_call_in_loop", of_call_in_loop},
    {"of_call_in_if", of_call_in_if},
    {"of_loop_call_loop", of_loop_call_loop},
    {"of_call_aL", of_call_aL},
    {"of_ret_alone", of_ret_alone},
    {"of_ret_twice", of_ret_twice},
    {"of_ret_in_if", of_ret_in_if},
    {"of_after_ret", of_after_ret},
    {"of_label_in_if", of_label_in_if},
    {"of_label_range", of_label_range},
    {"of_label_last", of_label_last},
    {"of_call_ps20", of_call_ps20},
    {"of_loop_ps20", of_loop_ps20},
    {"of_fill_head", of_fill_head},
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])
