// guest/d3d11draw.c の使うシェーダー (版 4.0)。scripts/guest/shader_asm.py が guest/d3d11draw_shaders.h にする。

// 頂点の値をそのまま渡す。
shader vs_pass vs_4_0
in v0.xyzw POSITION
in v1.xyzw TEXCOORD0
in v2.xyzw TEXCOORD1
out o0.xyzw SV_Position
out o1.xyzw TEXCOORD0
out o2.xyzw TEXCOORD1
mov o0.xyzw, v0.xyzw
mov o1.xyzw, v1.xyzw
mov o2.xyzw, v2.xyzw
ret

// 補間した値。
shader ps_pass ps_4_0
in v1.xyzw TEXCOORD0
out o0.xyzw SV_Target0
mov o0.xyzw, v1.xyzw
ret

// 画素の位置。
shader ps_place ps_4_0
in v0.xyzw SV_Position
out o0.xyzw SV_Target0
mov o0.xyzw, v0.xyzw
ret

// 段を自分で決める標本。
shader ps_sample ps_4_0
dcl_sampler s0, mode_default
dcl_resource_texture2d t0
in v1.xy TEXCOORD0
out o0.xyzw SV_Target0
dcl_temps 1
sample r0.xyzw, v1.xyxx, t0.xyzw, s0
mov o0.xyzw, r0.xyzw
ret

// 段を渡す標本。
shader ps_level ps_4_0
dcl_sampler s0, mode_default
dcl_resource_texture2d t0
in v1.xyz TEXCOORD0
out o0.xyzw SV_Target0
dcl_temps 1
sample_l r0.xyzw, v1.xyxx, t0.xyzw, s0, v1.z
mov o0.xyzw, r0.xyzw
ret

// 画素の横の番号で引いた表 cb1 の値に、cb0[0].x の番号の計算をする。
shader ps_ops ps_4_0
dcl_constantbuffer cb0[1], immediateIndexed
dcl_constantbuffer cb1[64], dynamicIndexed
in v0.x SV_Position
out o0.xyzw SV_Target0
dcl_temps 4
dcl_indexableTemp x0[4], 4
ftoi r0.x, v0.x
mov r1.xyzw, cb1[r0.x + 0].xyzw
mov r2.xyzw, r1.xyzw
ieq r0.y, cb0[0].x, l(1)
if_nz r0.y
exp r2.xyzw, r1.xyzw
else
ieq r0.y, cb0[0].x, l(2)
if_nz r0.y
log r2.xyzw, r1.xyzw
endif
ieq r0.y, cb0[0].x, l(3)
if_nz r0.y
rsq r2.xyzw, r1.xyzw
endif
ieq r0.y, cb0[0].x, l(4)
if_nz r0.y
sqrt r2.xyzw, r1.xyzw
endif
ieq r0.y, cb0[0].x, l(5)
if_nz r0.y
div r2.xyzw, r1.xyzw, r1.yzwx
endif
ieq r0.y, cb0[0].x, l(6)
if_nz r0.y
frc r2.xyzw, r1.xyzw
endif
ieq r0.y, cb0[0].x, l(7)
if_nz r0.y
round_ni r2.xy, r1.xyxx
round_ne r2.z, r1.z
round_z r2.w, r1.w
endif
ieq r0.y, cb0[0].x, l(8)
if_nz r0.y
ftoi r2.xy, r1.xyxx
itof r2.xy, r2.xyxx
ftou r2.zw, r1.xxxy
utof r2.zw, r2.xxzw
endif
ieq r0.y, cb0[0].x, l(9)
if_nz r0.y
min r2.xy, r1.xyxx, r1.yzyy
max r2.zw, r1.xxxy, r1.yyyz
endif
ieq r0.y, cb0[0].x, l(10)
if_nz r0.y
mov_sat r2.xyzw, r1.xyzw
endif
ieq r0.y, cb0[0].x, l(11)
if_nz r0.y
lt r2.x, r1.x, r1.y
ge r2.y, r1.x, r1.y
eq r2.z, r1.x, r1.y
ne r2.w, r1.x, r1.y
and r2.xyzw, r2.xyzw, l(0x3f800000, 0x3f800000, 0x3f800000, 0x3f800000)
endif
ieq r0.y, cb0[0].x, l(12)
if_nz r0.y
dp2 r2.x, r1.xyxx, r1.zwzz
dp3 r2.y, r1.xyzx, r1.yzwy
dp4 r2.z, r1.xyzw, r1.wzyx
mad r2.w, r1.x, r1.y, r1.z
endif
ieq r0.y, cb0[0].x, l(13)
if_nz r0.y
mul r2.xyzw, r1.xyzw, r1.yzwx
endif
ieq r0.y, cb0[0].x, l(14)
if_nz r0.y
add r2.xyzw, r1.xyzw, r1.yzwx
endif
ieq r0.y, cb0[0].x, l(15)
if_nz r0.y
mov r2.xyzw, l(0, 0, 0, 0)
mov r0.z, l(0)
loop
ige r0.w, r0.z, l(7)
breakc_nz r0.w
itof r3.x, r0.z
ge r3.x, r3.x, |r1.x|
breakc_nz r3.x
add r2.xyzw, r2.xyzw, r1.yzwx
iadd r0.z, r0.z, l(1)
endloop
endif
ieq r0.y, cb0[0].x, l(16)
if_nz r0.y
lt r0.z, r1.x, l(0.0)
discard_nz r0.z
mov r2.xyzw, -|r1.wzyx|
endif
ieq r0.y, cb0[0].x, l(17)
if_nz r0.y
mov x0[0].xyzw, r1.xyzw
mov x0[1].xyzw, r1.yzwx
mov x0[2].xyzw, -r1.xyzw
mov x0[3].xyzw, l(1.0, 2.0, 3.0, 4.0)
and r0.z, r0.x, l(3)
mov r2.xyzw, x0[r0.z + 0].xyzw
movc r2.xy, r0.zzzz, r2.xyxx, r1.zwzz
endif
endif
mov o0.xyzw, r2.xyzw
ret
