/* [`d3d9sm3flow.c`] の渡す、3.0 の頂点シェーダーの命令の列。 */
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
typedef struct {
    const char *name;
    const DWORD *code;
} SM3SHADER;

static const SM3SHADER SHADERS[] = {
    {"relative_input", relative_input},
    {"relative_output", relative_output},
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
    {"ifc_t_mixed", ifc_t_mixed},
    {"breakc_t_mixed", breakc_t_mixed},
    {"rep_endloop3", rep_endloop3},
    {"loop_endrep3", loop_endrep3},
    {"call_aL3", call_aL3},
    {"ifc_only24", ifc_only24},
    {"ifc_only25", ifc_only25},
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])
