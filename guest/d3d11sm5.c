/*
 * シェーダー模型 5.0 (vs_5_0・ps_5_0) で翻訳したシェーダーの描画。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "Texture2D t : register(t0); SamplerState s : register(s0); cbuffer C : register(b0) { float4 k; uint4 n; };\n"
    "struct IN { float4 p : SV_Position; float4 a : TEXCOORD0; float4 b : TEXCOORD1; };\n"
    "void moved_(float4 p : POSITION, float4 a : TEXCOORD0, float4 b : TEXCOORD1, out float4 q : SV_Position, out float4 c : TEXCOORD0, out float4 d : TEXCOORD1) { q = p; c = a * float4(1, 1, 2, 1); d = b; }\n"
    "float4 plain_(IN i) : SV_Target { return i.a * k + float4(i.p.xy, 0, 0); }\n"
    "float4 sample_(IN i) : SV_Target { return t.Sample(s, i.a.xy); }\n"
    "float4 level_(IN i) : SV_Target { return t.SampleLevel(s, i.a.xy, 1) + t.SampleBias(s, i.a.xy, 0.5) * 0.5; }\n"
    "float4 grad_(IN i) : SV_Target { return t.SampleGrad(s, i.a.xy, ddx(i.a.xy) * 2, ddy(i.a.xy) * 2); }\n"
    "float4 load_(IN i) : SV_Target { return t.Load(int3(int2(i.p.xy) & 3, 0)) + t.Load(int3(1, 2, 1)); }\n"
    "float4 cut_(IN i) : SV_Target { if (i.a.x < 0.5) discard; clip(i.a.y - 0.25); return i.a; }\n"
    "float4 slopes_(IN i) : SV_Target { float v = i.p.x * i.p.x * i.p.y; return float4(ddx_coarse(v), ddx_fine(v), ddy_coarse(v), ddy_fine(v)); }\n"
    "float4 recip_(IN i) : SV_Target { return rcp(float4(i.p.x, i.p.y - 4, i.p.x * 0.7 + 3, i.p.y * 1e-20)); }\n"
    "float4 bits_(IN i) : SV_Target { uint v = n.x * (uint)i.p.x + (uint)i.p.y; return float4(countbits(v), firstbithigh(v), firstbitlow(v), reversebits(v) >> 16); }\n"
    "float4 halves_(IN i) : SV_Target { float v = (i.p.x - 4) * 1234.5 * i.p.y; return float4(f32tof16(v), f16tof32(f32tof16(v * 0.001)), asfloat(n.y >> ((uint)i.p.x & 31)) , (n.z >> 3) & 0x1f); }\n"
    "float4 size_(IN i) : SV_Target { uint w, h, m; t.GetDimensions(1, w, h, m); return float4(w, h, m, 0); }\n"
    "static const uint B[8] = { 0x7f800000, 0xff800000, 0x7fc00000, 0x47800000, 0x477fefff, 0x33800001, 0x387fc000, 0x80000001 };\n"
    "static const uint H[8] = { 0x7c00, 0xfc00, 0x7fff, 0x0001, 0x03ff, 0x8001, 0x7bff, 0xffffffff };\n"
    "float4 ends_(IN i) : SV_Target { uint x = (uint)i.p.x, y = (uint)i.p.y; return float4(f32tof16(asfloat(B[x])), f16tof32(H[x]), firstbithigh(H[x] - y), firstbithigh(asint(H[x] - y))); }\n";

static const char *const PIXELS[] = {"plain_", "sample_", "level_", "grad_", "load_", "cut_", "slopes_", "recip_", "bits_", "halves_", "size_", "ends_"};

static COMPILE compile;

static const void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

void entry(void) {
    static const DWORD CONSTANTS[8] = {0x3f800000, 0x3f000000, 0x40000000, 0x3e800000, 0x01234567, 0x3f812345, 0xdeadbeef, 7};
    static DWORD texels[16 + 4];
    static const DWORD SAMPLER[13] = {0x15, 3, 3, 3, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    TEXTURE2 desc = {4, 4, 2, 1, BYTES, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[2] = {{texels, 16, 0}, {texels + 16, 8, 0}};
    TARGET into;
    void *memory, *view, *sampler, *constants, *moved;
    DWORD at, size, stage;
    const void *code;
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    library = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(library, "D3DCompile");
    for (at = 0; at < MANY(texels); at++) {
        texels[at] = next() * 0x101u;
    }
    memory = texture(&desc, data);
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &view));
    sampler = state(DEVICE3_CREATE_SAMPLER_STATE, SAMPLER);
    constants = buffer(sizeof CONSTANTS, BIND_CB);
    update(constants, CONSTANTS);
    code = build("moved_", "vs_5_0", &size);
    must("moved", DEV(MAKE_SHADER, DEVICE3_CREATE_VERTEX_SHADER)(device, code, size, NULL, &moved));
    into = target(8, 8, FLOATS);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_CONSTANT_BUFFERS)(context, 0, 1, &constants);
    /* 初めは頂点をそのまま渡す組、次に vs_5_0 の頂点シェーダー。 */
    for (stage = 0; stage < 2; stage++) {
        if (stage == 1) {
            CTX(SHADER_CALL, CONTEXT2_VS_SET_SHADER)(context, moved, NULL, 0);
        }
        for (at = 0; at < (stage == 0 ? MANY(PIXELS) : 2); at++) {
            code = build(PIXELS[at], "ps_5_0", &size);
            use(shader(code, size));
            clear(&into, 9, 9, 9, 9);
            whole(0.5f, 0, 0, 1, 1, 0.5f, 0.25f);
            show(PIXELS[at], &into, 1);
        }
    }
    ExitProcess(42);
}
