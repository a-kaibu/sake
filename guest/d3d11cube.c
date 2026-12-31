/*
 * Direct3D 11 のキューブテクスチャの標本の答え: 面の選び方と面の中の座標、面の境の混ぜ、段の選び方。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "TextureCube<float4> t : register(t0); SamplerState s : register(s0);\n"
    "float2 at(float4 p) { return float2((p.x - 0.5) * 0.15625 - 1.15625, (p.y - 0.5) * 0.6875 - 1.03125); }\n"
    "float4 xp_(float4 p : SV_Position) : SV_Target { float u = at(p).x, v = at(p).y; return t.SampleLevel(s, float3(1, v, u), 0); }\n"
    "float4 xn_(float4 p : SV_Position) : SV_Target { float u = at(p).x, v = at(p).y; return t.SampleLevel(s, float3(-1, v, u), 0); }\n"
    "float4 yp_(float4 p : SV_Position) : SV_Target { float u = at(p).x, v = at(p).y; return t.SampleLevel(s, float3(u, 1, v), 0); }\n"
    "float4 yn_(float4 p : SV_Position) : SV_Target { float u = at(p).x, v = at(p).y; return t.SampleLevel(s, float3(u, -1, v), 0); }\n"
    "float4 zp_(float4 p : SV_Position) : SV_Target { float u = at(p).x, v = at(p).y; return t.SampleLevel(s, float3(u, v, 1), 0); }\n"
    "float4 zn_(float4 p : SV_Position) : SV_Target { float u = at(p).x, v = at(p).y; return t.SampleLevel(s, float3(u, v, -1), 0); }\n"
    "float4 long_(float4 p : SV_Position) : SV_Target { float u = at(p).x, v = at(p).y; return t.SampleLevel(s, float3(u * 3.0, 3.0, v * 3.0), 0); }\n"
    "float4 ties_(float4 p : SV_Position) : SV_Target { float a = floor(p.x / 2.0) - 4.0, b = floor(p.x) - 2.0 * floor(p.x / 2.0); return t.SampleLevel(s, p.y < 1.0 ? float3(1, 1, a / 4.0) : p.y < 2.0 ? float3(a / 4.0, -1, b * 2.0 - 1.0) : p.y < 3.0 ? float3(-1, a / 4.0, -1) : float3(b * 2.0 - 1.0, b * 2.0 - 1.0, b * 2.0 - 1.0) * (a < 0.0 ? 1.0 : -1.0), 0); }\n"
    "float4 level_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, float3(0.3, -0.2, 1), (p.x - 0.5) / 7.0 + (p.y - 0.5) * 0.03); }\n"
    "float4 slope_(float4 p : SV_Position) : SV_Target { float k = p.y < 2.0 ? 0.37 : 0.9; return t.Sample(s, float3((p.x - 8.0) * k / 4.0, (p.y - 2.0) * k / 4.0, 1)); }\n"
    "float4 turn_(float4 p : SV_Position) : SV_Target { return t.Sample(s, float3((p.x - 8.0) / 6.0, 1.0 - abs(p.x - 8.0) / 9.0, (p.y - 2.0) / 3.0)); }\n";

static COMPILE compile;
static TARGET into, wide;

static void *build(const char *entry, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_4_0", 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static void *sampler_of(DWORD filter, DWORD address) {
    static float border[4] = {0.25f, 0.5f, 0.75f, 1.0f};
    DWORD desc[13] = {filter, address, address, address, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    void *made = NULL;
    DWORD x;
    for (x = 0; x < 4; x++) {
        desc[7 + x] = *(DWORD *)&border[x];
    }
    must("sampler", DEV(MAKE, DEVICE3_CREATE_SAMPLER_STATE)(device, desc, &made));
    return made;
}

static void looked_into(const char *name, TARGET *to, void *shader_, void *srv, void *sampler) {
    float view[6] = {0, 0, 16, 4, 0, 1};
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &to->view, NULL);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
    use(shader_);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show(name, to, 1);
}

static void looked(const char *name, void *shader_, void *srv, void *sampler) { looked_into(name, &into, shader_, srv, sampler); }

void entry(void) {
    static DWORD texels[6][16 + 4 + 1];
    static const char *const SHADERS[] = {"xp_", "xn_", "yp_", "yn_", "zp_", "zn_", "long_", "ties_", "level_", "slope_", "turn_"};
    static const DWORD FILTERS[] = {0, 0x15, 0x14, 0x15, 0x01};
    static const DWORD ADDRESS[] = {1, 1, 3, 4, 3};
    static const char *const NAMES[] = {"point_wrap", "linear_wrap", "linear_point_mip_clamp", "linear_border", "point_linear_mip"};
    TEXTURE2 desc = {4, 4, 3, 6, 28, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 4};
    INITIAL data[18];
    void *memory, *view = NULL, *shaders[11], *code;
    DWORD size, x, face, mip, round, which;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11cube: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    for (face = 0; face < 6; face++) {
        DWORD at = 0;
        for (x = 0; x < 21; x++) {
            texels[face][x] = next() | (next() << 24);
        }
        for (mip = 0; mip < 3; mip++) {
            DWORD edge = 4 >> mip;
            data[face * 3 + mip].memory = texels[face] + at;
            data[face * 3 + mip].pitch = edge * 4;
            data[face * 3 + mip].slice = 0;
            at += edge * edge;
        }
    }
    memory = texture(&desc, data);
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &view));
    for (which = 0; which < 11; which++) {
        code = build(SHADERS[which], &size);
        must(SHADERS[which], DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &shaders[which]));
    }
    into = target(16, 4, 28);
    wide = target(16, 4, 2);
    for (round = 0; round < 5; round++) {
        void *sampler = sampler_of(FILTERS[round], ADDRESS[round]);
        put(NAMES[round]);
        done();
        for (which = 0; which < 11; which++) {
            looked(SHADERS[which], shaders[which], view, sampler);
        }
        if (round == 1 || round == 4) {
            for (which = 0; which < 11; which++) {
                looked_into(SHADERS[which], &wide, shaders[which], view, sampler);
            }
        }
    }
    put("d3d11cube: end\r\n");
    ExitProcess(42);
}
