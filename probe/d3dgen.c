/* 反射の測定に使うシェーダーを実機のコンパイラで作り、語を書く (測定用)。 */
#include "out.h"
IMPORT DWORD WINAPI D3DCompile(const void *source, DWORD size, LPCSTR name, const void *macros, void *include, LPCSTR entry, LPCSTR target, DWORD flags, DWORD effect, void **code, void **errors);
typedef void *(WINAPI *POINTER)(void *);
typedef DWORD(WINAPI *COUNT)(void *);
#define SLOT(type, object, slot) ((type)(*(void ***)(object))[slot])
#define S(...) #__VA_ARGS__
static const struct { const char *name, *target; DWORD flags; const char *source; } SHADERS[] = {
{"vs40", "vs_4_0", 0, S(
  struct Light { float3 at; float power; int kind; bool on; float2 pad[2]; };
  cbuffer Frame { row_major float4x4 world; float4x4 view; float3x2 small; row_major float2x3 wide; float unused = 3; };
  cbuffer Lights : register(b3) { Light lights[4]; Light one; uint count; bool flag = true; float4 tint = float4(1,2,3,4); int2 pair[3]; };
  cbuffer Packed { float4 a : packoffset(c1); float b : packoffset(c0.y); };
  float loose; int gone;
  void main(float3 pos : POSITION, float2 uv : TEXCOORD1, uint id : SV_VertexID, int4 bone : BLENDINDICES, float weight : BLENDWEIGHT7, out float4 clip : SV_Position, out float2 to : TEXCOORD0, out nointerpolation uint kind : KIND, out float fog : FOG) {
    float4 p = mul(world, float4(pos, 1)); p = mul(p, view); p.xy += mul(small, float2(uv)).xy + mul(wide, pos).xy;
    [loop] for (uint i = 0; i < count; i++) { p.xyz += lights[i].at * lights[i].power * loose; if (lights[i].on) p.x += one.pad[1].y; }
    clip = p + a * b + (flag ? tint : 0) + pair[id % 3].xyxy; to = uv.yx; kind = id ^ asuint(bone.x) >> 2; fog = weight; } )},
{"ps40", "ps_4_0", 0, S(
  Texture2D diffuse; Texture2D<int2> ints; TextureCube<float3> cube; Texture3D vol; Texture1DArray<unorm float> line1; Texture2DMS<float4, 4> ms; Buffer<uint> list; Texture2D many[3] : register(t9);
  SamplerState smp; SamplerComparisonState cmp : register(s5); tbuffer Table { float4 rows[2]; float last; }
  float4 main(float4 at : SV_Position, float2 uv : TEXCOORD, float3 n : NORMAL, nointerpolation int k : KIND, bool front : SV_IsFrontFace, out float4 two : SV_Target2, out float depth : SV_Depth) : SV_Target0 {
    float4 c = diffuse.Sample(smp, uv) + diffuse.SampleLevel(smp, uv, 1) + diffuse.SampleGrad(smp, uv, uv, uv.yx) + diffuse.SampleBias(smp, uv, .5);
    c.x += diffuse.SampleCmp(cmp, uv, .5); c += ints.Load(int3(at.xy, 0)).xyxy; c.xyz += cube.Sample(smp, n); c += vol.Sample(smp, n) + line1.Sample(smp, uv).x + ms.Load(int2(at.xy), 2) + list[k] + many[1].Sample(smp, uv) + many[2].Sample(smp, uv);
    if (c.w < .5) discard; switch (k) { case 0: c += rows[0]; break; case 1: c *= last; break; default: c -= ddx(uv.x); break; }
    two = front ? c : rows[1]; depth = c.z; float t[4] = { c.x, c.y, uv.x, uv.y }; return c * t[k & 3] + (int4)c / 3; } )},
{"gs40", "gs_4_0", 0, S(
  struct V { float4 at : SV_Position; float2 uv : TEXCOORD; uint l : SV_RenderTargetArrayIndex; };
  [maxvertexcount(7)] void main(triangleadj float4 p[6] : SV_Position, uint id : SV_PrimitiveID, inout TriangleStream<V> s) { V v = (V)0; for (int i = 0; i < 6; i += 2) { v.at = p[i]; v.uv = p[i].xy; v.l = id; s.Append(v); } s.RestartStrip(); s.Append(v); } )},
{"vs41", "vs_4_1", 0, S( float4 main(float4 p : POSITION, uint i : SV_InstanceID) : SV_Position { return p * i; } )},
{"ps41", "ps_4_1", 0, S( Texture2D t; SamplerState s; float4 main(float2 uv : A, uint i : SV_SampleIndex) : SV_Target { return t.Gather(s, uv) * i; } )},
{"cs40", "cs_4_0", 0, S( RWByteAddressBuffer o; ByteAddressBuffer q; [numthreads(8, 4, 1)] void main(uint3 i : SV_DispatchThreadID) { o.Store(i.x * 4, q.Load(i.y * 4)); } )},
{"vs91", "vs_4_0_level_9_1", 0, S( float4x4 m; void main(float4 p : POSITION, float2 u : TEXCOORD, out float4 q : SV_Position, out float2 v : TEXCOORD) { q = mul(p, m); v = u; } )},
{"ps93", "ps_4_0_level_9_3", 0, S( Texture2D t; SamplerState s; float4 k; float4 main(float4 p : SV_Position, float2 u : TEXCOORD) : SV_Target { return t.Sample(s, u) * k; } )},
{"ps50", "ps_5_0", 0, S(
  interface Shape { float area(float2 at); }; class Box : Shape { float2 size; float area(float2 at) { return size.x * at.y; } }; class Ball : Shape { float r; float area(float2 at) { return r * at.x; } };
  cbuffer Things { Box box; Ball ball; double wide; double2 both; }; Shape shape; Shape shapes[2];
  struct Item { float3 a; uint b; }; StructuredBuffer<Item> items; RWStructuredBuffer<Item> out1 : register(u4); RWTexture2D<uint> img; AppendStructuredBuffer<float> app; RWBuffer<float4> buf; globallycoherent RWByteAddressBuffer raw;
  Texture2D tex; SamplerState smp;
  float4 main(float4 at : SV_Position, sample float2 uv : TEXCOORD, uint cov : SV_Coverage, out uint covered : SV_Coverage) : SV_Target {
    uint old; InterlockedAdd(img[uint2(at.xy)], 1, old); out1[old].b = items[old].b; app.Append(shape.area(uv)); buf[old] = at; raw.InterlockedMax(4, old); covered = cov & 3;
    float d = (float)(wide * both.y); return tex.GatherRed(smp, uv) + shapes[1].area(uv) + d + EvaluateAttributeAtSample(uv, 1).xyxy + countbits(old) + mad(d, d, d); } )},
{"cs50", "cs_5_0", 0, S(
  groupshared uint shared1[16]; struct P { float4 a; int b[2]; }; RWStructuredBuffer<P> ps : register(u1); ConsumeStructuredBuffer<uint> eat; RWTexture3D<float4> vol; cbuffer C { uint n; min16float part; };
  [numthreads(2, 3, 5)] void main(uint3 g : SV_GroupID, uint i : SV_GroupIndex, uint3 t : SV_GroupThreadID) { for (uint z = 0; z < 16; z++) shared1[z] = z; InterlockedAdd(shared1[i & 15], n); GroupMemoryBarrierWithGroupSync(); ps.IncrementCounter(); ps[eat.Consume()].b[1] = shared1[g.x & 15] + (int)part; vol[t] = 1; } )},
{"hs50", "hs_5_0", 0, S(
  struct C { float e[3] : SV_TessFactor; float i : SV_InsideTessFactor; float3 mid : MIDDLE; }; struct V { float3 p : POSITION; };
  C pat(InputPatch<V, 4> v, uint id : SV_PrimitiveID) { C c; c.e[0] = c.e[1] = v[0].p.x; c.e[2] = id; c.i = 2; c.mid = v[3].p; return c; }
  [domain("tri")] [partitioning("fractional_odd")] [outputtopology("triangle_ccw")] [outputcontrolpoints(3)] [patchconstantfunc("pat")] [maxtessfactor(9.0)]
  V main(InputPatch<V, 4> v, uint i : SV_OutputControlPointID) { V o; o.p = v[i].p * 2; return o; } )},
{"ds50", "ds_5_0", 0, S(
  struct C { float e[4] : SV_TessFactor; float i[2] : SV_InsideTessFactor; }; struct V { float3 p : POSITION; };
  [domain("quad")] float4 main(C c, float2 uv : SV_DomainLocation, const OutputPatch<V, 9> v) : SV_Position { return float4(lerp(v[0].p, v[8].p, uv.x), uv.y); } )},
{"gs50", "gs_5_0", 0, S(
  struct A { float4 a : AAA; }; struct B { float2 b : BBB; uint c : CCC; };
  [instance(3)] [maxvertexcount(2)] void main(point float4 p[1] : POSITION, uint i : SV_GSInstanceID, inout PointStream<A> s, inout PointStream<B> t) { A a; a.a = p[0]; s.Append(a); B b; b.b = p[0].xy; b.c = i; t.Append(b); } )},
{"ps51", "ps_5_1", 0, S(
  Texture2D t[4] : register(t2, space3); SamplerState s : register(s0, space1); struct K { float4 c; }; ConstantBuffer<K> k : register(b1, space2); cbuffer M : register(b7) { float z; }; RWBuffer<int> u;
  float4 main(float2 uv : A, nointerpolation uint i : I) : SV_Target { u[i] = 1; return t[NonUniformResourceIndex(i)].Sample(s, uv) * k.c * z; } )},
{"mini", "ps_5_0", 0, S( min16float4 main(min16float4 c : COLOR, min16uint i : I) : SV_Target { return c * i; } )},
{"debug", "ps_4_0", 5, S( float4 k; float4 main(float4 c : COLOR) : SV_Target { float4 r = c; if (c.x > 0) r = k; return r; } )},
{"ps90", "ps_4_0_level_9_0", 0, S( float4 main(float4 c : COLOR) : SV_Target { return c; } )},
{"ps91", "ps_4_0_level_9_1", 0, S( float4 main(float4 c : COLOR) : SV_Target { return c; } )},
{"vs93", "vs_4_0_level_9_3", 0, S( float4 main(float4 c : COLOR) : SV_Position { return c; } )},
{"early", "ps_5_0", 0, S( [earlydepthstencil] float4 main(float4 c : COLOR) : SV_Target { return c; } )},
{"depth", "ps_5_0", 0, S( float main(float4 c : COLOR, out uint s : SV_StencilRef) : SV_DepthGreaterEqual { s = 1; return c.x; } )},
{"empty", "vs_5_0", 0, S( void main() {} )},
{"kin", "ps_5_0", 0, S(
  interface One { float f(float x); }; interface Two { float g(float x); };
  class Base { float b; }; class Mid : Base, One { float m; float f(float x) { return m * x + b; } }; class Leaf : Mid, Two { float l; float g(float x) { return l * x + m; } };
  cbuffer K { Base base; Mid mid; Leaf leaf; Leaf again; Mid mids[2]; float4 v; float4 w; float4x4 p; row_major float4x4 q; }; cbuffer Z { struct { float4 v; Leaf inner; } odd; float4 last; };
  One one; Two two; One many[3]; Two more[2]; Texture2D tex[3]; SamplerState smp; cbuffer Same { float4 tex_1; };
  float4 main(float4 c : COLOR) : SV_Target { return one.f(c.x) + two.g(c.y) + many[1].f(c.z) + many[2].f(c.w) + more[1].g(c.x) + v + mul(mul(w, p), q) + base.b + mid.m + leaf.l + again.b + mids[1].m + odd.v + odd.inner.l + last + tex[1].Sample(smp, c.xy) + tex[2].Sample(smp, c.xy) + tex_1; } )},
{"ps20", "ps_2_0", 0, S( float4 k; float4 main(float4 c : COLOR) : COLOR { return c * k; } )},
{"lib50", "lib_5_0", 0, S( cbuffer F { float4 k; }; Texture2D t; SamplerState s; export float4 shade(float4 c, in out float2 u, out int o) { o = 1; u += 1; return c * k * t.SampleLevel(s, u, 0); } export float twice(float x) { return x * 2; } )},
};
void entry(void) {
    DWORD i, k; out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof SHADERS / sizeof SHADERS[0]; i++) {
        void *code = NULL, *errors = NULL; char hex[72];
        DWORD hr = D3DCompile(SHADERS[i].source, length(SHADERS[i].source), "reflect.hlsl", NULL, NULL, SHADERS[i].name[0] == 'l' ? NULL : "main", SHADERS[i].target, SHADERS[i].flags, 0, &code, &errors);
        put("== "); put(SHADERS[i].name); put(" "); put_hex(hr); put("\r\n");
        if (errors) { put("-- "); put(SLOT(POINTER, errors, 3)(errors)); put("\r\n"); }
        if (code) { const unsigned char *p = SLOT(POINTER, code, 3)(code); DWORD n = SLOT(COUNT, code, 4)(code);
            for (k = 0; k < n; k++) { hex[2 * (k % 32)] = "0123456789abcdef"[p[k] >> 4]; hex[2 * (k % 32) + 1] = "0123456789abcdef"[p[k] & 15]; if (k % 32 == 31 || k + 1 == n) { hex[2 * (k % 32) + 2] = 0; put(hex); put("\r\n"); } } }
    }
    ExitProcess(42);
}
