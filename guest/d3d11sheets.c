/*
 * Direct3D 11 の 2D テクスチャの枚の並びを読む答え: 枚の番号の丸めと止め方、見え方の最初の枚と数、段と取り方との組み合わせ。
 * 装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

/* 列ごとに枚の番号 -1 から 0.25 ずつ。行ごとに段を 0 と 1 にする。 */
static const char SOURCE[] =
    "Texture2DArray<float4> sheets : register(t0); Texture2DArray<float> depths : register(t1); SamplerState taken : register(s0); Texture2D<float4> flat_ : register(t2); SamplerComparisonState compare : register(s1);\n"
    "float slice_of(float4 p) { return (p.x - 0.5) * 0.25 - 1.0; }\n"
    "float4 take_(float4 p : SV_Position) : SV_Target { return sheets.Sample(taken, float3(p.y * 0.125, 0.3, slice_of(p))); }\n"
    "float4 flat_take(float4 p : SV_Position) : SV_Target { return flat_.Sample(taken, float2(p.y * 0.125, 0.3)); }\n"
    "float4 level_(float4 p : SV_Position) : SV_Target { return sheets.SampleLevel(taken, float3(0.3, 0.6, slice_of(p)), floor(p.y)); }\n"
    "float4 cmp_(float4 p : SV_Position) : SV_Target { return depths.SampleCmpLevelZero(compare, float3(p.y * 0.125, 0.3, slice_of(p)), 0.5).xxxx; }\n";

static COMPILE compile;
static TARGET into;

static void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    DWORD answer = compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors);
    if (answer != 0 && errors != NULL) {
        put(SLOT(BLOB_DATA, errors, 3)(errors));
    }
    must(entry, answer);
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static void *sampler_of(DWORD filter, DWORD func) {
    DWORD desc[13] = {filter, 1, 1, 1, 0, 1, func, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    void *made = NULL;
    must("sampler", DEV(MAKE, DEVICE3_CREATE_SAMPLER_STATE)(device, desc, &made));
    return made;
}

static void looked(const char *name, void *shader_, void *srv) {
    float view[6] = {0, 0, 16, 4, 0, 1};
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &into.view, NULL);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    use(shader_);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show(name, &into, 1);
    {
        void *none = NULL;
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &none);
    }
}

static void looked_deep(const char *name, void *shader_, void *srv) {
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 1, 1, &srv);
    looked(name, shader_, NULL);
}

void entry(void) {
    static float depths[4][16];
    TEXTURE2 deep = {4, 4, 1, 4, 41, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL deep_data[4];
    DWORD deep_desc[6] = {41, 5, 0, 1, 0, 4};
    void *deep_view = NULL, *behind;
    static DWORD texels[4][64];
    TEXTURE2 desc = {4, 4, 3, 4, 28, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[12];
    DWORD srv_desc[6] = {28, 5, 0, 3, 0, 4};
    DWORD some_desc[6] = {28, 5, 0, 3, 1, 2};
    void *flat_memory, *flat_view = NULL, *flat_take_, *samplers[2], *memory, *whole_view = NULL, *some_view = NULL, *code, *take_, *level_, *cmp_;
    DWORD slice, mip, x, size;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11sheets: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    for (slice = 0; slice < 4; slice++) {
        DWORD at = 0;
        for (mip = 0; mip < 3; mip++) {
            DWORD edge = 4 >> mip;
            for (x = 0; x < edge * edge; x++) {
                texels[slice][at + x] = 0x40404040u + slice * 0x00001020u + mip * 0x00200000u + x * 7u;
            }
            data[slice * 3 + mip].memory = texels[slice] + at;
            data[slice * 3 + mip].pitch = edge * 4;
            data[slice * 3 + mip].slice = 0;
            at += edge * edge;
        }
    }
    desc.mips = 3;
    desc.array = 4;
    memory = texture(&desc, data);
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, srv_desc, &whole_view));
    for (slice = 0; slice < 4; slice++) {
        for (x = 0; x < 16; x++) {
            depths[slice][x] = (float)((x % 4) * 0.25f + slice * 0.1f);
        }
        deep_data[slice].memory = depths[slice];
        deep_data[slice].pitch = 16;
        deep_data[slice].slice = 0;
    }
    behind = texture(&deep, deep_data);
    must("srv3", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, behind, deep_desc, &deep_view));
    must("srv2", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, some_desc, &some_view));
    code = build("take_", "ps_4_0", &size);
    must("take", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &take_));
    code = build("flat_take", "ps_4_0", &size);
    must("flat", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &flat_take_));
    {
        TEXTURE2 one = desc;
        one.array = 1;
        flat_memory = texture(&one, data);
        must("flat_view", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, flat_memory, NULL, &flat_view));
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 2, 1, &flat_view);
    }
    code = build("level_", "ps_4_0", &size);
    must("level", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &level_));
    code = build("cmp_", "ps_4_1", &size);
    must("cmp", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &cmp_));
    into = target(16, 4, 28);
    samplers[0] = sampler_of(0, 1);
    samplers[1] = sampler_of(0x80, 2);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 2, samplers);
    looked("point", take_, whole_view);
    looked("point_some", take_, some_view);
    looked("point_level", level_, whole_view);
    looked("point_level_some", level_, some_view);
    looked_deep("compare", cmp_, deep_view);
    samplers[0] = sampler_of(0x15, 1);
    samplers[1] = sampler_of(0x94, 4);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 2, samplers);
    looked("linear", take_, whole_view);
    looked("linear_flat", flat_take_, NULL);
    looked("linear_level", level_, some_view);
    looked_deep("compare_linear", cmp_, deep_view);
    put("d3d11sheets: end\r\n");
    ExitProcess(42);
}
