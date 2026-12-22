/* シェーダーの規則を測るための命令の列 (並びは d3d9check.h と同じ)。右の注は SDK の書き方。
 * 検査の答え (d3d9rule.c) と、装置で作る答え (d3d9make.c) の両方に使う。 */
#ifndef SAKE_GUEST_D3D9SHADERS_H
#define SAKE_GUEST_D3D9SHADERS_H

#include "d3d9.h"

/* 整数の定数の数だけ繰り返す vs_2_0。 */
static const DWORD loop_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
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
/* 繰り返しの中だけで書いた r1 を、後で読む。 */
static const DWORD loop_only_write[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 2,0,0,0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 繰り返しの中で、書くより前に読む。 */
static const DWORD loop_later_write[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 2,0,0,0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0x800F0002u, 0x80E40001u, /* mov r2, r1 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* defi の無い整数の定数。 */
static const DWORD loop_constant[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    2, 0x01000026u, 0xF0E40003u, /* rep i3 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い番号の整数の定数。 */
static const DWORD loop_range[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    2, 0x01000026u, 0xF0E40010u, /* rep i16 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 二重の繰り返し。 */
static const DWORD loop_nested[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    2, 0x01000026u, 0xF0E40001u, /* rep i1 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 始まりの無い endrep。 */
static const DWORD loop_unopened[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 終わりの無い rep。 */
static const DWORD loop_unclosed[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の後の defi。 */
static const DWORD defi_late[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 2,0,0,0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 同じ番号の defi。 */
static const DWORD defi_twice[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 2,0,0,0 */
    6, 0x05000030u, 0xF00F0000u, 0x00000003u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 3,0,0,0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* vs_1_1 の defi。 */
static const DWORD defi_vs11[] = {
    1, 0xFFFE0101u, /* vs_1_1 */
    3, 0x0000001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    6, 0x00000030u, 0xF00F0000u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i0, 2,0,0,0 */
    3, 0x00000001u, 0xC00F0000u, 0x90E40000u, /* mov oPos, v0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い番号への defi。 */
static const DWORD defi_range[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0010u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i16, 2,0,0,0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40000u, /* mov oPos, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* defi の後の def と dcl。 */
static const DWORD defi_then_def[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    6, 0x05000030u, 0xF00F0001u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i1, 2,0,0,0 */
    6, 0x05000051u, 0xA00F0000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, /* def c0, 0,0,0,0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    6, 0x05000030u, 0xF00F0002u, 0x00000002u, 0x00000000u, 0x00000000u, 0x00000000u, /* defi i2, 2,0,0,0 */
    3, 0x02000001u, 0xC00F0000u, 0x90E40000u, /* mov oPos, v0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書く先が元と同じ lrp。 */
static const DWORD lrp_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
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
/* vs_2_0 の飽和。 */
static const DWORD saturate_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    3, 0x02000001u, 0x801F0000u, 0xA0E40000u, /* mov_sat r0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* テクスチャの色をそのまま出す ps_1_1。 */
static const DWORD modulate_ps11[] = {
    1, 0xFFFF0101u, /* ps_1_1 */
    2, 0x00000042u, 0xB00F0000u, /* tex t0 */
    3, 0x00000001u, 0x800F0000u, 0xB0E40000u, /* mov r0, t0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 算術の後の tex。 */
static const DWORD late_tex_ps11[] = {
    1, 0xFFFF0101u, /* ps_1_1 */
    3, 0x00000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    2, 0x00000042u, 0xB00F0000u, /* tex t0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* tex の無い t0 を読む。 */
static const DWORD unread_ps11[] = {
    1, 0xFFFF0101u, /* ps_1_1 */
    3, 0x00000001u, 0x800F0000u, 0xB0E40000u, /* mov r0, t0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r0 を書かない。 */
static const DWORD silent_ps11[] = {
    1, 0xFFFF0101u, /* ps_1_1 */
    2, 0x00000042u, 0xB00F0000u, /* tex t0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い段の tex。 */
static const DWORD stage_ps11[] = {
    1, 0xFFFF0101u, /* ps_1_1 */
    2, 0x00000042u, 0xB00F0004u, /* tex t4 */
    3, 0x00000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* r0 の色だけを書く。 */
static const DWORD partial_ps11[] = {
    1, 0xFFFF0101u, /* ps_1_1 */
    2, 0x00000042u, 0xB00F0000u, /* tex t0 */
    3, 0x00000001u, 0x80070000u, 0xB0E40000u, /* mov r0.xyz, t0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 使う命令を全て含む ps_2_0。 */
static const DWORD wide_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* ps_2_0 の入れ替え。 */
static const DWORD swizzle_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 一つの命令で二つの座標。 */
static const DWORD coordinates_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0000u, /* dcl t0 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0001u, /* dcl t1 */
    4, 0x03000002u, 0x800F0000u, 0xB0E40000u, 0xB0E40001u, /* add r0, t0, t1 */
    4, 0x03000002u, 0x800F0000u, 0xB0E40000u, 0xB0E40000u, /* add r0, t0, t0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの命令の定数の数。 */
static const DWORD constants_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    5, 0x04000004u, 0x800F0000u, 0xA0E40000u, 0xA0E40001u, 0xA0E40001u, /* mad r0, c0, c1, c1 */
    5, 0x04000004u, 0x800F0000u, 0xA0E40000u, 0xA0E40001u, 0xA0E40002u, /* mad r0, c0, c1, c2 */
    5, 0x04000004u, 0x800F0000u, 0xA0E40000u, 0xA0E40000u, 0xA0E40000u, /* mad r0, c0, c0, c0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つに並べていない rcp と、色の成分への rcp。 */
static const DWORD scalar_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    3, 0x02000006u, 0x80080000u, 0x80E40001u, /* rcp r0.w, r1 */
    3, 0x02000006u, 0x80070000u, 0x80550001u, /* rcp r0.xyz, r1.y */
    3, 0x02000006u, 0x800F0000u, 0x80000001u, /* rcp r0, r1.x */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 標本した値での標本。 */
static const DWORD dependent_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 五度目の標本。 */
static const DWORD chain_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* oC0 への add。 */
static const DWORD output_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    4, 0x03000002u, 0x800F0800u, 0x80E40000u, 0xA0E40000u, /* add oC0, r0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 の色だけ。 */
static const DWORD partial_output_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x02000001u, 0x80070800u, 0xA0E40000u, /* mov oC0.xyz, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 への飽和。 */
static const DWORD saturate_output_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x801F0800u, 0x80E40000u, /* mov_sat oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 入れ替えた元を oC0 へ。 */
static const DWORD swizzle_output_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x800F0800u, 0x80000000u, /* mov oC0, r0.x */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oC0 を読む。 */
static const DWORD read_output_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    3, 0x02000001u, 0x800F0000u, 0x80E40800u, /* mov r0, oC0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書く先が元と同じ命令。 */
static const DWORD same_target_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 成分の決まった命令。 */
static const DWORD masks_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 宣言の無い座標と標本化。 */
static const DWORD undeclared_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0010000u, /* dcl t0.x */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40000u, /* mov r0, t0 */
    3, 0x02000001u, 0x800F0000u, 0xB0E40001u, /* mov r0, t1 */
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40801u, /* texld r0, t0, s1 */
    3, 0x02000001u, 0x800F0800u, 0xA0E40000u, /* mov oC0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い番号のレジスタ。 */
static const DWORD registers_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB00F0008u, /* dcl t8 */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    3, 0x02000001u, 0x800F000Cu, 0xA0E40000u, /* mov r12, c0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    3, 0x02000001u, 0x800F0800u, 0x80E4000Cu, /* mov oC0, r12 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 頂点の色と、立方体と立体の標本化。 */
static const DWORD color_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 一部だけ書いた r0 を全て読む。 */
static const DWORD partial_unread_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x02000001u, 0x80010000u, 0xA0000000u, /* mov r0.x, c0.x */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない成分と宣言していない成分を読む。 */
static const DWORD unread_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x90070000u, /* dcl_position v0.xyz */
    3, 0x02000001u, 0x80010000u, 0xA0000000u, /* mov r0.x, c0.x */
    3, 0x02000001u, 0x800F0001u, 0x80E40000u, /* mov r1, r0 */
    4, 0x03000002u, 0x80080001u, 0x90FF0000u, 0xA0000000u, /* add r1.w, v0.w, c0.x */
    3, 0x02000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一つの命令の定数と入力の数。 */
static const DWORD ports_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    3, 0x0200001Fu, 0x80000003u, 0x900F0001u, /* dcl_normal v1 */
    4, 0x03000002u, 0x800F0000u, 0xA0E40000u, 0xA0E40001u, /* add r0, c0, c1 */
    4, 0x03000002u, 0x800F0000u, 0x90E40000u, 0x90E40001u, /* add r0, v0, v1 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* oPos を書かない。 */
static const DWORD silent_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 無い番号の出力と入力。 */
static const DWORD texcoord_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0010u, /* dcl_position v16 */
    3, 0x02000001u, 0xE00F0008u, 0xA0E40000u, /* mov oT8, c0 */
    3, 0x02000001u, 0xD00F0002u, 0xA0E40000u, /* mov oD2, c0 */
    3, 0x02000001u, 0x800F000Cu, 0xA0E40000u, /* mov r12, c0 */
    3, 0x02000001u, 0xC00F0000u, 0xA0E40100u, /* mov oPos, c256 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD arithmetic_ps20_head[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    6, 0x05000051u, 0xA00F0000u, 0x3F800000u, 0x3F800000u, 0x3F800000u, 0x3F800000u, /* def c0, 1,1,1,1 */
    0,
};
static const DWORD arithmetic_ps20_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    0,
};
static const DWORD arithmetic_ps20_tail[] = {
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD sampling_ps20_head[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0xB0030000u, /* dcl t0.xy */
    3, 0x0200001Fu, 0x90000000u, 0xA00F0800u, /* dcl_2d s0 */
    0,
};
static const DWORD sampling_ps20_body[] = {
    4, 0x03000042u, 0x800F0000u, 0xB0E40000u, 0xA0E40800u, /* texld r0, t0, s0 */
    0,
};
static const DWORD sampling_ps20_tail[] = {
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD instructions_vs20_head[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    0,
};
static const DWORD instructions_vs20_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    0,
};
static const DWORD instructions_vs20_tail[] = {
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};

/* vs_1_1 で書いていない成分と宣言の一部の成分。 */
static const DWORD unread_vs11[] = {
    1, 0xFFFE0101u, /* vs_1_1 */
    3, 0x0000001Fu, 0x80000000u, 0x90070000u, /* dcl_position v0.xyz */
    3, 0x00000001u, 0x80010000u, 0xA0000000u, /* mov r0.x, c0.x */
    3, 0x00000001u, 0x800F0001u, 0x80E40000u, /* mov r1, r0 */
    3, 0x00000001u, 0x800F0002u, 0x80E40005u, /* mov r2, r5 */
    3, 0x00000001u, 0x800F0003u, 0x90E40000u, /* mov r3, v0 */
    3, 0x00000001u, 0xC00F0000u, 0x80E40001u, /* mov oPos, r1 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 一度も書いていない r5 と、宣言の無い v1 を読む。 */
static const DWORD unwritten_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    3, 0x0200001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    3, 0x02000001u, 0x800F0002u, 0x80E40005u, /* mov r2, r5 */
    3, 0x02000001u, 0x800F0000u, 0x90E40001u, /* mov r0, v1 */
    3, 0x02000001u, 0x80030000u, 0x90E40002u, /* mov r0.xy, v2 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40002u, /* mov oPos, r2 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書く先が元と同じ命令と、成分の決まった命令。 */
static const DWORD same_target_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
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
/* vs_2_0 の一つに並べていない元。 */
static const DWORD scalar_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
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
/* 命令の後の定義と宣言、二度の定義と宣言。 */
static const DWORD late_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 読めない成分が一つと三つのとき。 */
static const DWORD single_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* ps_2_0 の一つに並べていない元。 */
static const DWORD scalars_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* ps_2_0 に無い命令と終わりの飽和。 */
static const DWORD opcodes_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 四度の標本の後で、書き直した r0。 */
static const DWORD rewrite_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 四度の標本の後の、書き直した r0 を座標にした標本。 */
static const DWORD rewrite_other_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 四度の標本の後の、一部だけ書き直した r0 を座標にした標本。 */
static const DWORD partial_chain_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 標本した値が座標でない成分にだけある標本。 */
static const DWORD component_chain_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 別々のレジスタへの五つの標本。 */
static const DWORD separate_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 違う深さの元を足した座標。 */
static const DWORD mixed_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 読めない成分を二度読む。 */
static const DWORD twice_ps20[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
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
/* 宣言の無い入力と、無い番号のレジスタを二度読む。 */
static const DWORD twice_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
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
/* 書いていない r1 を二度読む。 */
static const DWORD twice_vs11[] = {
    1, 0xFFFE0101u, /* vs_1_1 */
    3, 0x0000001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    3, 0x00000001u, 0x800F0001u, 0x80E40002u, /* mov r1, r2 */
    3, 0x00000001u, 0x800F0001u, 0x80E40002u, /* mov r1, r2 */
    3, 0x00000001u, 0x800F0001u, 0x90E40001u, /* mov r1, v1 */
    3, 0x00000001u, 0x800F0001u, 0x90E40001u, /* mov r1, v1 */
    4, 0x00000002u, 0x800F0001u, 0x80E40003u, 0x80E40003u, /* add r1, r3, r3 */
    4, 0x00000002u, 0x800F0001u, 0x80E40004u, 0x80E40005u, /* add r1, r4, r5 */
    3, 0x00000001u, 0xC00F0000u, 0x90E40000u, /* mov oPos, v0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の後の def と dcl と、二度の def と dcl。 */
static const DWORD late_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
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
/* 256 番の定数。 */
static const DWORD constant_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    3, 0x02000001u, 0x800F0000u, 0xA0E40100u, /* mov r0, c256 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 書いていない a0 と、a0 の範囲。 */
static const DWORD relative_vs20[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    4, 0x03000001u, 0x800F0000u, 0xA0E42001u, 0xB0000000u, /* mov r0, c[a0.x+1] */
    3, 0x0200002Eu, 0xB0010000u, 0xA0000000u, /* mova a0.x, c0.x */
    4, 0x03000001u, 0x800F0000u, 0xA0E42001u, 0xB0550000u, /* mov r0, c[a0.y+1] */
    4, 0x03000001u, 0x800F0000u, 0xA0E4212Cu, 0xB0000000u, /* mov r0, c[a0.x+300] */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の数を増やす mov の列 (ps_2_0)。 */
static const DWORD fill_ps20_head[] = {
    1, 0xFFFF0200u, /* ps_2_0 */
    6, 0x05000051u, 0xA00F0000u, 0x3F800000u, 0x3F800000u, 0x3F800000u, 0x3F800000u, /* def c0, 1,1,1,1 */
    0,
};
static const DWORD fill_ps20_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    0,
};
static const DWORD cost_pow_ps20[] = {
    4, 0x03000020u, 0x80080001u, 0x80FF0000u, 0x80FF0000u, /* pow r1.w, r0.w, r0.w */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_nrm_ps20[] = {
    3, 0x02000024u, 0x80070001u, 0x80E40000u, /* nrm r1.xyz, r0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_crs_ps20[] = {
    4, 0x03000021u, 0x80070001u, 0x80E40000u, 0xA0E40000u, /* crs r1.xyz, r0, c0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_lrp_ps20[] = {
    5, 0x04000012u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, 0x80E40000u, /* lrp r1, r0, c0, r0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_abs_ps20[] = {
    3, 0x02000023u, 0x800F0001u, 0x80E40000u, /* abs r1, r0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_cmp_ps20[] = {
    5, 0x04000058u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, 0x80E40000u, /* cmp r1, r0, c0, r0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_dp2add_ps20[] = {
    5, 0x0400005Au, 0x80010001u, 0x80E40000u, 0xA0E40000u, 0x80000000u, /* dp2add r1.x, r0, c0, r0.x */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_frc_ps20[] = {
    3, 0x02000013u, 0x800F0001u, 0x80E40000u, /* frc r1, r0 */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_plain_ps20[] = {
    4, 0x03000002u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* add r1, r0, c0 */
    4, 0x03000005u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* mul r1, r0, c0 */
    5, 0x04000004u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, 0x80E40000u, /* mad r1, r0, c0, r0 */
    4, 0x03000008u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* dp3 r1, r0, c0 */
    4, 0x03000009u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* dp4 r1, r0, c0 */
    4, 0x0300000Au, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* min r1, r0, c0 */
    4, 0x0300000Bu, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* max r1, r0, c0 */
    3, 0x02000006u, 0x80080001u, 0x80000000u, /* rcp r1.w, r0.x */
    3, 0x02000007u, 0x80080001u, 0x80000000u, /* rsq r1.w, r0.x */
    3, 0x0200000Eu, 0x80080001u, 0x80000000u, /* exp r1.w, r0.x */
    3, 0x0200000Fu, 0x80080001u, 0x80000000u, /* log r1.w, r0.x */
    3, 0x02000001u, 0x800F0800u, 0x80E40000u, /* mov oC0, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の数を増やす mov の列 (vs_2_0)。 */
static const DWORD fill_vs20_head[] = {
    1, 0xFFFE0200u, /* vs_2_0 */
    0,
};
static const DWORD fill_vs20_body[] = {
    3, 0x02000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    0,
};
static const DWORD cost_pow_vs20[] = {
    4, 0x03000020u, 0x80080001u, 0x80FF0000u, 0x80FF0000u, /* pow r1.w, r0.w, r0.w */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_nrm_vs20[] = {
    3, 0x02000024u, 0x80070001u, 0x80E40000u, /* nrm r1.xyz, r0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_crs_vs20[] = {
    4, 0x03000021u, 0x80070001u, 0x80E40000u, 0xA0E40000u, /* crs r1.xyz, r0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_lrp_vs20[] = {
    5, 0x04000012u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, 0x80E40000u, /* lrp r1, r0, c0, r0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_abs_vs20[] = {
    3, 0x02000023u, 0x800F0001u, 0x80E40000u, /* abs r1, r0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_rep_vs20[] = {
    2, 0x01000026u, 0xF0E40000u, /* rep i0 */
    3, 0x02000001u, 0x800F0001u, 0xA0E40000u, /* mov r1, c0 */
    1, 0x00000027u, /* endrep */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_frc_vs20[] = {
    3, 0x02000013u, 0x80030001u, 0x80E40000u, /* frc r1.xy, r0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_sub_vs20[] = {
    4, 0x03000003u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* sub r1, r0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_slt_vs20[] = {
    4, 0x0300000Cu, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* slt r1, r0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_sge_vs20[] = {
    4, 0x0300000Du, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* sge r1, r0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_lit_vs20[] = {
    3, 0x02000010u, 0x800F0001u, 0x80E40000u, /* lit r1, r0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_dst_vs20[] = {
    4, 0x03000011u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* dst r1, r0, c0 */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_plain_vs20[] = {
    4, 0x03000002u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* add r1, r0, c0 */
    4, 0x03000005u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* mul r1, r0, c0 */
    5, 0x04000004u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, 0x80E40000u, /* mad r1, r0, c0, r0 */
    4, 0x03000008u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* dp3 r1, r0, c0 */
    4, 0x03000009u, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* dp4 r1, r0, c0 */
    4, 0x0300000Au, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* min r1, r0, c0 */
    4, 0x0300000Bu, 0x800F0001u, 0x80E40000u, 0xA0E40000u, /* max r1, r0, c0 */
    3, 0x02000006u, 0x80080001u, 0x80000000u, /* rcp r1.w, r0.x */
    3, 0x02000007u, 0x80080001u, 0x80000000u, /* rsq r1.w, r0.x */
    3, 0x0200000Eu, 0x80080001u, 0x80000000u, /* exp r1.w, r0.x */
    3, 0x0200000Fu, 0x80080001u, 0x80000000u, /* log r1.w, r0.x */
    3, 0x0200002Eu, 0xB0010000u, 0x80000000u, /* mova a0.x, r0.x */
    3, 0x02000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 命令の数を増やす mov の列 (vs_1_1)。 */
static const DWORD fill_vs11_head[] = {
    1, 0xFFFE0101u, /* vs_1_1 */
    3, 0x0000001Fu, 0x80000000u, 0x900F0000u, /* dcl_position v0 */
    0,
};
static const DWORD fill_vs11_body[] = {
    3, 0x00000001u, 0x800F0000u, 0xA0E40000u, /* mov r0, c0 */
    0,
};
static const DWORD cost_exp_vs11[] = {
    3, 0x0000000Eu, 0x80080001u, 0x80000000u, /* exp r1.w, r0.x */
    3, 0x00000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_log_vs11[] = {
    3, 0x0000000Fu, 0x80080001u, 0x80000000u, /* log r1.w, r0.x */
    3, 0x00000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD cost_rcp_vs11[] = {
    3, 0x00000006u, 0x80080001u, 0x80000000u, /* rcp r1.w, r0.x */
    3, 0x00000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
static const DWORD instructions_vs11[] = {
    3, 0x00000001u, 0x800F0001u, 0x80E40000u, /* mov r1, r0 */
    3, 0x00000001u, 0xC00F0000u, 0x80E40000u, /* mov oPos, r0 */
    1, 0x0000FFFFu, /* end */
    0,
};
/* 名前と命令の列。 */
typedef struct {
    const char *name;
    const DWORD *code;
} SHADER;

static const SHADER SHADERS[] = {
    {"loop_vs20", loop_vs20},
    {"loop_only_write", loop_only_write},
    {"loop_later_write", loop_later_write},
    {"loop_constant", loop_constant},
    {"loop_range", loop_range},
    {"loop_nested", loop_nested},
    {"loop_unopened", loop_unopened},
    {"loop_unclosed", loop_unclosed},
    {"defi_late", defi_late},
    {"defi_twice", defi_twice},
    {"defi_vs11", defi_vs11},
    {"defi_range", defi_range},
    {"defi_then_def", defi_then_def},
    {"lrp_vs20", lrp_vs20},
    {"saturate_vs20", saturate_vs20},
    {"modulate_ps11", modulate_ps11},
    {"late_tex_ps11", late_tex_ps11},
    {"unread_ps11", unread_ps11},
    {"silent_ps11", silent_ps11},
    {"stage_ps11", stage_ps11},
    {"partial_ps11", partial_ps11},
    {"wide_ps20", wide_ps20},
    {"swizzle_ps20", swizzle_ps20},
    {"coordinates_ps20", coordinates_ps20},
    {"constants_ps20", constants_ps20},
    {"scalar_ps20", scalar_ps20},
    {"dependent_ps20", dependent_ps20},
    {"chain_ps20", chain_ps20},
    {"output_ps20", output_ps20},
    {"partial_output_ps20", partial_output_ps20},
    {"saturate_output_ps20", saturate_output_ps20},
    {"swizzle_output_ps20", swizzle_output_ps20},
    {"read_output_ps20", read_output_ps20},
    {"same_target_ps20", same_target_ps20},
    {"masks_ps20", masks_ps20},
    {"undeclared_ps20", undeclared_ps20},
    {"registers_ps20", registers_ps20},
    {"color_ps20", color_ps20},
    {"partial_unread_ps20", partial_unread_ps20},
    {"unread_vs20", unread_vs20},
    {"ports_vs20", ports_vs20},
    {"silent_vs20", silent_vs20},
    {"texcoord_vs20", texcoord_vs20},
    {"unread_vs11", unread_vs11},
    {"unwritten_vs20", unwritten_vs20},
    {"same_target_vs20", same_target_vs20},
    {"scalar_vs20", scalar_vs20},
    {"late_ps20", late_ps20},
    {"single_ps20", single_ps20},
    {"scalars_ps20", scalars_ps20},
    {"opcodes_ps20", opcodes_ps20},
    {"rewrite_ps20", rewrite_ps20},
    {"rewrite_other_ps20", rewrite_other_ps20},
    {"partial_chain_ps20", partial_chain_ps20},
    {"component_chain_ps20", component_chain_ps20},
    {"separate_ps20", separate_ps20},
    {"mixed_ps20", mixed_ps20},
    {"twice_ps20", twice_ps20},
    {"twice_vs20", twice_vs20},
    {"twice_vs11", twice_vs11},
    {"late_vs20", late_vs20},
    {"constant_vs20", constant_vs20},
    {"relative_vs20", relative_vs20},
};
#define SHADER_COUNT (sizeof SHADERS / sizeof SHADERS[0])

/* 同じ命令を `times` 回並べた列。命令の数の限りを測る。 */
typedef struct {
    const char *name;
    const DWORD *head, *body, *tail;
    DWORD times;
} LONGSHADER;

static const LONGSHADER LONG_SHADERS[] = {
    {"arithmetic_ps20.63", arithmetic_ps20_head, arithmetic_ps20_body, arithmetic_ps20_tail, 63},
    {"arithmetic_ps20.64", arithmetic_ps20_head, arithmetic_ps20_body, arithmetic_ps20_tail, 64},
    {"sampling_ps20.32", sampling_ps20_head, sampling_ps20_body, sampling_ps20_tail, 32},
    {"sampling_ps20.33", sampling_ps20_head, sampling_ps20_body, sampling_ps20_tail, 33},
    {"instructions_vs20.255", instructions_vs20_head, instructions_vs20_body, instructions_vs20_tail, 255},
    {"instructions_vs20.256", instructions_vs20_head, instructions_vs20_body, instructions_vs20_tail, 256},
    {"cost_pow_ps20", fill_ps20_head, fill_ps20_body, cost_pow_ps20, 64},
    {"cost_nrm_ps20", fill_ps20_head, fill_ps20_body, cost_nrm_ps20, 64},
    {"cost_crs_ps20", fill_ps20_head, fill_ps20_body, cost_crs_ps20, 64},
    {"cost_lrp_ps20", fill_ps20_head, fill_ps20_body, cost_lrp_ps20, 64},
    {"cost_abs_ps20", fill_ps20_head, fill_ps20_body, cost_abs_ps20, 64},
    {"cost_cmp_ps20", fill_ps20_head, fill_ps20_body, cost_cmp_ps20, 64},
    {"cost_dp2add_ps20", fill_ps20_head, fill_ps20_body, cost_dp2add_ps20, 64},
    {"cost_frc_ps20", fill_ps20_head, fill_ps20_body, cost_frc_ps20, 64},
    {"cost_plain_ps20", fill_ps20_head, fill_ps20_body, cost_plain_ps20, 64},
    {"cost_pow_vs20", fill_vs20_head, fill_vs20_body, cost_pow_vs20, 256},
    {"cost_nrm_vs20", fill_vs20_head, fill_vs20_body, cost_nrm_vs20, 256},
    {"cost_crs_vs20", fill_vs20_head, fill_vs20_body, cost_crs_vs20, 256},
    {"cost_lrp_vs20", fill_vs20_head, fill_vs20_body, cost_lrp_vs20, 256},
    {"cost_abs_vs20", fill_vs20_head, fill_vs20_body, cost_abs_vs20, 256},
    {"cost_rep_vs20", fill_vs20_head, fill_vs20_body, cost_rep_vs20, 256},
    {"cost_frc_vs20", fill_vs20_head, fill_vs20_body, cost_frc_vs20, 256},
    {"cost_sub_vs20", fill_vs20_head, fill_vs20_body, cost_sub_vs20, 256},
    {"cost_slt_vs20", fill_vs20_head, fill_vs20_body, cost_slt_vs20, 256},
    {"cost_sge_vs20", fill_vs20_head, fill_vs20_body, cost_sge_vs20, 256},
    {"cost_lit_vs20", fill_vs20_head, fill_vs20_body, cost_lit_vs20, 256},
    {"cost_dst_vs20", fill_vs20_head, fill_vs20_body, cost_dst_vs20, 256},
    {"cost_plain_vs20", fill_vs20_head, fill_vs20_body, cost_plain_vs20, 256},
    {"cost_exp_vs11", fill_vs11_head, fill_vs11_body, cost_exp_vs11, 128},
    {"cost_log_vs11", fill_vs11_head, fill_vs11_body, cost_log_vs11, 128},
    {"cost_rcp_vs11", fill_vs11_head, fill_vs11_body, cost_rcp_vs11, 128},
    {"instructions_vs11", fill_vs11_head, fill_vs11_body, instructions_vs11, 126},
};
#define LONG_COUNT (sizeof LONG_SHADERS / sizeof LONG_SHADERS[0])

#endif
