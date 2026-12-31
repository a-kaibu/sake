/*
 * Direct3D 11 の 2D テクスチャの線形の標本の丸めの答え。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "Texture2D<float4> t : register(t0); SamplerState s : register(s0);\n"
    "float2 at(float4 p) { return float2((p.x - 0.5) / 32.0 + 1.0 / 64.0, (p.y - 0.5) / 16.0 + 0.3); }\n"
    "float4 take_(float4 p : SV_Position) : SV_Target { return t.Sample(s, at(p)); }\n"
    "float4 bent_(float4 p : SV_Position) : SV_Target { return t.Sample(s, at(p)) * (1.0 + p.x * 1e-12); }\n"
    "float4 swizzled_(float4 p : SV_Position) : SV_Target { return t.Sample(s, at(p)).bgra; }\n"
    "float4 solid_(float4 p : SV_Position) : SV_Target { return float4(t.Sample(s, at(p)).rgb, 1); }\n"
    "float4 biased_(float4 p : SV_Position) : SV_Target { return t.SampleBias(s, at(p), 0); }\n"
    "float4 graded_(float4 p : SV_Position) : SV_Target { return t.SampleGrad(s, at(p), float2(1.0 / 32, 0), float2(0, 1.0 / 16)); }\n"
    "float4 between_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, at(p), 0.5); }\n"
    "float4 level_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, at(p), 0); }\n";

static COMPILE compile;
static TARGET into, wide, blue;

static void *build(const char *entry, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_4_0", 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static void *sampler_of(DWORD filter, DWORD address) {
    DWORD desc[13] = {filter, address, address, address, 0, 1, 1, 0, 0, 0, 0, 0, 0x7F7FFFFF};
    void *made = NULL;
    must("sampler", DEV(MAKE, DEVICE3_CREATE_SAMPLER_STATE)(device, desc, &made));
    return made;
}

static void looked_into(const char *name, TARGET *target_, void *shader_, void *srv, void *sampler) {
    float view[6] = {0, 0, 16, 4, 0, 1};
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &target_->view, NULL);
    CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, view);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 1, &srv);
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &sampler);
    use(shader_);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show(name, target_, 1);
}

static void looked(const char *name, void *shader_, void *srv, void *sampler) { looked_into(name, &into, shader_, srv, sampler); }

/* 形 `format` (一画素 `bytes` バイト) の 4×4 の一段のテクスチャ。中身は `memory` の先頭から。 */
static void *formed(DWORD format, DWORD bytes, const void *memory) {
    TEXTURE2 desc = {4, 4, 1, 1, format, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data = {memory, 4 * bytes, 0};
    void *made = NULL;
    must("formed", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture(&desc, &data), NULL, &made));
    return made;
}

void entry(void) {
    static DWORD texels[32];
    TEXTURE2 desc = {4, 4, 3, 1, 28, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[3];
    void *solid_, *biased_, *graded_, *between_, *blend_ = NULL, *masked_ = NULL, *bent_, *swizzled_, *mipped, *single, *all = NULL, *one = NULL, *take_, *level_, *code, *samplers[4];
    DWORD size, x, mip, at = 0, round;
    static const DWORD FILTERS[] = {0x15, 0x15, 0x14, 0x14};
    static const DWORD ADDRESS[] = {1, 3, 1, 3};
    static const char *const NAMES[] = {"wrap_mip", "clamp_mip", "wrap_bi", "clamp_bi"};
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11filterfine: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    for (x = 0; x < 32; x++) {
        texels[x] = next() | (next() << 24);
    }
    for (mip = 0; mip < 3; mip++) {
        DWORD edge = 4 >> mip;
        data[mip].memory = texels + at;
        data[mip].pitch = edge * 4;
        data[mip].slice = 0;
        at += edge * edge;
    }
    for (x = 0; x < 16; x++) {
        put_hex(texels[x]);
        put(" ");
    }
    put("\r\n");
    mipped = texture(&desc, data);
    desc.mips = 1;
    single = texture(&desc, data);
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, mipped, NULL, &all));
    must("srv1", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, single, NULL, &one));
    code = build("take_", &size);
    must("take", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &take_));
    code = build("bent_", &size);
    must("bent", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &bent_));
    code = build("swizzled_", &size);
    must("swizzled", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &swizzled_));
    code = build("solid_", &size);
    must("solid", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &solid_));
    code = build("biased_", &size);
    must("biased", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &biased_));
    code = build("graded_", &size);
    must("graded", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &graded_));
    code = build("between_", &size);
    must("between", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &between_));
    {
        static DWORD blend[66];
        blend[2] = 1;
        blend[3] = 5;
        blend[4] = 6;
        blend[5] = 1;
        blend[6] = 1;
        blend[7] = 1;
        blend[8] = 1;
        blend[9] = 15;
        must("blend", DEV(MAKE, DEVICE3_CREATE_BLEND_STATE)(device, blend, &blend_));
        blend[2] = 0;
        blend[3] = 2;
        blend[4] = 1;
        blend[9] = 7;
        must("masked", DEV(MAKE, DEVICE3_CREATE_BLEND_STATE)(device, blend, &masked_));
    }
    code = build("level_", &size);
    must("level", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &level_));
    into = target(16, 4, 28);
    wide = target(16, 4, 2);
    blue = target(16, 4, 87);
    for (round = 0; round < 4; round++) {
        samplers[round] = sampler_of(FILTERS[round], ADDRESS[round]);
        put(NAMES[round]);
        done();
        looked("take_mips", take_, all, samplers[round]);
        looked("level_mips", level_, all, samplers[round]);
        looked("take_one", take_, one, samplers[round]);
        looked("level_one", level_, one, samplers[round]);
        looked("bent_one", bent_, one, samplers[round]);
        looked("swizzled_one", swizzled_, one, samplers[round]);
        looked_into("blue_one", &blue, take_, one, samplers[round]);
        looked("solid_one", solid_, one, samplers[round]);
        looked("biased_one", biased_, one, samplers[round]);
        looked("graded_one", graded_, one, samplers[round]);
        looked("between_mips", between_, all, samplers[round]);
        {
            static float factor[4];
            static float black[4];
            CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, into.view, black);
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, blend_, factor, 0xFFFFFFFF);
            looked("blended_one", take_, one, samplers[round]);
            CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, into.view, black);
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, masked_, factor, 0xFFFFFFFF);
            looked("masked_one", take_, one, samplers[round]);
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, NULL, factor, 0xFFFFFFFF);
        }
        if (round == 2) {
            looked_into("wide_one", &wide, take_, one, samplers[round]);
        }
    }
    {
        static const DWORD FORMS[][2] = {{87, 4}, {88, 4}, {61, 1}, {65, 1}, {49, 2}, {29, 4}, {11, 8}, {10, 8}, {2, 16}};
        static const char *const SHOWN[] = {"bgra8", "bgrx8", "r8", "a8", "r8g8", "srgb8", "rgba16", "rgba16f", "rgba32f"};
        static float reals[64];
        static DWORD halves[32];
        for (x = 0; x < 64; x++) {
            reals[x] = (float)(next() & 1023) / 1023.0f;
        }
        for (x = 0; x < 32; x++) {
            halves[x] = (0x3800u + (next() & 0x7FF)) | ((0x3800u + (next() & 0x7FF)) << 16);
        }
        samplers[0] = sampler_of(0x15, 1);
        for (round = 0; round < sizeof FORMS / sizeof FORMS[0]; round++) {
            const void *memory = FORMS[round][0] == 2 ? (const void *)reals : FORMS[round][0] == 10 ? (const void *)halves : (const void *)texels;
            looked(SHOWN[round], take_, formed(FORMS[round][0], FORMS[round][1], memory), samplers[0]);
        }
        {
            TARGET deep = target(16, 4, 28);
            clear(&deep, 0, 0, 0, 0);
            looked_into("deep_one", &deep, take_, one, samplers[0]);
        }
    }
    put("d3d11filterfine: end\r\n");
    ExitProcess(42);
}
