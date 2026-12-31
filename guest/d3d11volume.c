/*
 * Direct3D 11 の 3D テクスチャの標本の答え: 点と線形、奥行きの端、段の選び方と混ぜ。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

typedef struct { DWORD width, height, depth, mips, format, usage, bind, cpu, misc; } TEXTURE3;

static const char SOURCE[] =
    "Texture3D<float4> t : register(t0); Texture2D<float4> u : register(t1); SamplerState s : register(s0);\n"
    "float4 take_(float4 p : SV_Position) : SV_Target { return t.Sample(s, float3((p.x - 0.5) / 14.0 - 0.05, 0.3 + (p.y - 0.5) * 0.07, (p.x - 0.5) / 13.0 - 0.1 + (p.y - 0.5) * 0.11)); }\n"
    "float4 deep_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, float3(0.4, 0.6, ((p.x - 0.5) + (p.y - 0.5) * 16.0) / 56.0 - 0.07), 0); }\n"
    "float4 level_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, float3(0.3, 0.55, 0.45), (p.x - 0.5) / 7.0 + (p.y - 0.5) * 0.03); }\n"
    "float4 slope_(float4 p : SV_Position) : SV_Target { float k = p.y < 2.0 ? 1.0 : 3.0; return t.Sample(s, float3(0.3, 0.55, p.x * k / 16.0)); }\n"
    "float4 flat_(float4 p : SV_Position) : SV_Target { return u.SampleLevel(s, float2(0.3, 0.55), (p.x - 0.5) / 7.0 + (p.y - 0.5) * 0.03); }\n"
    "float4 slant_(float4 p : SV_Position) : SV_Target { float k = p.y < 2.0 ? 1.37 : 2.9; return t.Sample(s, float3(0.3, 0.55, p.x * k / 16.0)); }\n"
    "float4 lean_(float4 p : SV_Position) : SV_Target { float k = p.y < 2.0 ? 1.37 : 2.9; return u.Sample(s, float2(p.x * k / 16.0, 0.55)); }\n"
    "float4 bent_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, float3(0.4, 0.6, ((p.x - 0.5) + (p.y - 0.5) * 16.0) / 56.0 - 0.07), 0) * (1.0 + p.x * 1e-12); }\n";

static COMPILE compile;
static TARGET into;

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

static void looked(const char *name, void *shader_, void *srv, void *sampler) {
    float view[6] = {0, 0, 16, 4, 0, 1};
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &into.view, NULL);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
    use(shader_);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show(name, &into, 1);
}

void entry(void) {
    static DWORD texels[64 + 8 + 1];
    static const char *const SHADERS[] = {"take_", "deep_", "level_", "slope_", "bent_", "flat_", "slant_", "lean_"};
    static const DWORD FILTERS[] = {0, 0x15, 0x14, 0, 0x15, 0x15};
    static const DWORD ADDRESS[] = {3, 3, 1, 1, 4, 2};
    static const char *const NAMES[] = {"point_clamp", "linear_clamp", "linear_point_mip_wrap", "point_wrap", "linear_border", "linear_mirror"};
    TEXTURE3 desc = {4, 4, 4, 3, 28, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[3];
    DWORD some_desc[4] = {28, 8, 1, 1};
    void *memory = NULL, *all = NULL, *some = NULL, *shaders[8], *code;
    DWORD size, x, mip, at = 0, round, which;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11volume: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    for (x = 0; x < 73; x++) {
        texels[x] = next() | (next() << 24);
    }
    for (mip = 0; mip < 3; mip++) {
        DWORD edge = 4 >> mip;
        data[mip].memory = texels + at;
        data[mip].pitch = edge * 4;
        data[mip].slice = edge * edge * 4;
        at += edge * edge * edge;
    }
    must("texture3d", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_3D)(device, &desc, data, &memory));
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &all));
    must("srv_some", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, some_desc, &some));
    for (which = 0; which < 8; which++) {
        code = build(SHADERS[which], &size);
        must(SHADERS[which], DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &shaders[which]));
    }
    {
        static DWORD flat[16 + 4 + 1];
        TEXTURE2 two = {4, 4, 3, 1, 28, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
        INITIAL levels[3];
        void *behind = NULL;
        DWORD start = 0;
        for (x = 0; x < 21; x++) {
            flat[x] = next() | (next() << 24);
        }
        for (mip = 0; mip < 3; mip++) {
            DWORD edge = 4 >> mip;
            levels[mip].memory = flat + start;
            levels[mip].pitch = edge * 4;
            levels[mip].slice = 0;
            start += edge * edge;
        }
        must("flat", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture(&two, levels), NULL, &behind));
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 1, 1, &behind);
    }
    into = target(16, 4, 28);
    for (round = 0; round < 6; round++) {
        void *sampler = sampler_of(FILTERS[round], ADDRESS[round]);
        put(NAMES[round]);
        done();
        for (which = 0; which < 8; which++) {
            looked(SHADERS[which], shaders[which], all, sampler);
        }
        looked("some_take", shaders[0], some, sampler);
        looked("some_level", shaders[2], some, sampler);
    }
    put("d3d11volume: end\r\n");
    ExitProcess(42);
}
