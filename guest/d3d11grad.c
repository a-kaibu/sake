/*
 * Direct3D 11 の sample_b と sample_d の答え: 足す段、渡した傾きからの段と異方性の足跡。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "Texture2D<float4> t : register(t0); SamplerState s : register(s0);\n"
    "float2 at(float4 p) { return float2(p.x * 0.09375 - 0.25, p.y * 0.21875 + 0.0625); }\n"
    "float4 bias_(float4 p : SV_Position) : SV_Target { return t.SampleBias(s, at(p), (p.x - 8.0) * 0.375 + (p.y - 2.0) * 0.0625); }\n"
    "float4 biasslope_(float4 p : SV_Position) : SV_Target { float k = p.y < 2.0 ? 2.5 : 5.0; return t.SampleBias(s, at(p) * k, (p.x - 8.0) * 0.25); }\n"
    "float4 biasfar_(float4 p : SV_Position) : SV_Target { float b = p.x < 4.0 ? -100.0 : p.x < 8.0 ? 100.0 : p.x < 12.0 ? 15.99 : 0.001953125; return t.SampleBias(s, at(p) * 3.0, b); }\n"
    "float4 grad_(float4 p : SV_Position) : SV_Target { float k = exp2((p.x - 8.0) * 0.375 + p.y * 0.0625) / 16.0; return t.SampleGrad(s, at(p), float2(k, 0), float2(0, k)); }\n"
    "float4 skew_(float4 p : SV_Position) : SV_Target { float a = (p.x - 8.0) / 32.0, b = (p.y - 2.0) / 8.0; return t.SampleGrad(s, at(p), float2(a, b), float2(0.125, a * 0.5)); }\n"
    "float4 thin_(float4 p : SV_Position) : SV_Target { float a = exp2((p.x - 8.0) * 0.5) / 16.0; return t.SampleGrad(s, at(p), float2(a, a * 0.25), float2(0, p.y / 64.0)); }\n"
    "float4 mix_(float4 p : SV_Position) : SV_Target { float odd = p.x - 2.0 * floor(p.x / 2.0); float a = odd < 1.0 ? 0.5 : p.y < 2.0 ? 0.03125 : 0.09375; return t.SampleGrad(s, at(p), float2(a, 0), float2(0, p.x < 8.0 ? 0.0625 : 0.125)); }\n"
    "float4 rows_(float4 p : SV_Position) : SV_Target { float odd = p.y - 2.0 * floor(p.y / 2.0); float a = odd < 1.0 ? (p.x - 0.5) / 16.0 : 0.0625; return t.SampleGrad(s, at(p), float2(a, 0.015625), float2(0.015625, 0.0625)); }\n"
    "float4 still_(float4 p : SV_Position) : SV_Target { float a = p.x < 4.0 ? 0.0 : p.x < 8.0 ? 1e30 : p.x < 12.0 ? 1e-30 : -0.5; return t.SampleGrad(s, at(p), float2(a, 0), float2(0, p.y < 2.0 ? 0.0 : a)); }\n";

static COMPILE compile;
static TARGET into, wide;

static void *build(const char *entry, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_4_0", 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static void *sampler_of(DWORD filter, DWORD anisotropy, float bias, float least, float most) {
    DWORD desc[13] = {filter, 1, 1, 1, 0, anisotropy, 1, 0, 0, 0, 0, 0, 0};
    void *made = NULL;
    desc[4] = *(DWORD *)&bias;
    desc[11] = *(DWORD *)&least;
    desc[12] = *(DWORD *)&most;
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
    static DWORD texels[2][256 + 64 + 16 + 4 + 1];
    static const char *const SHADERS[] = {"bias_", "biasslope_", "biasfar_", "grad_", "skew_", "thin_", "still_", "mix_", "rows_"};
    static const struct { const char *name; DWORD filter, anisotropy; float bias, least, most; DWORD picture; } ROUNDS[] = {
        {"trilinear_flat", 0x15, 1, 0, 0, 1000.0f, 0},
        {"point_flat", 0, 1, 0, 0, 1000.0f, 0},
        {"trilinear_biased", 0x15, 1, 0.75f, 0.5f, 2.5f, 0},
        {"trilinear_noise", 0x15, 1, 0, 0, 1000.0f, 1},
        {"aniso4", 0x55, 4, 0, 0, 1000.0f, 1},
        {"aniso16_biased", 0x55, 16, -0.5f, 0, 1000.0f, 1},
    };
    TEXTURE2 desc = {16, 16, 5, 1, 28, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[5];
    void *views[2] = {NULL, NULL}, *shaders[9], *code;
    DWORD size, x, mip, picture, round, which;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11grad: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    for (picture = 0; picture < 2; picture++) {
        DWORD at = 0;
        for (mip = 0; mip < 5; mip++) {
            DWORD edge = 16 >> mip;
            for (x = 0; x < edge * edge; x++) {
                texels[picture][at + x] = picture == 0 ? 0xFF000000u | (mip * 60) | ((240 - mip * 60) << 8) | ((mip * 17) << 16) : next() | (next() << 24);
            }
            data[mip].memory = texels[picture] + at;
            data[mip].pitch = edge * 4;
            data[mip].slice = 0;
            at += edge * edge;
        }
        must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture(&desc, data), NULL, &views[picture]));
    }
    for (which = 0; which < 9; which++) {
        code = build(SHADERS[which], &size);
        must(SHADERS[which], DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &shaders[which]));
    }
    into = target(16, 4, 28);
    wide = target(16, 4, 2);
    for (round = 0; round < sizeof ROUNDS / sizeof ROUNDS[0]; round++) {
        void *sampler = sampler_of(ROUNDS[round].filter, ROUNDS[round].anisotropy, ROUNDS[round].bias, ROUNDS[round].least, ROUNDS[round].most);
        put(ROUNDS[round].name);
        done();
        for (which = 0; which < 9; which++) {
            looked(SHADERS[which], shaders[which], views[ROUNDS[round].picture], sampler);
            looked_into(SHADERS[which], &wide, shaders[which], views[ROUNDS[round].picture], sampler);
        }
    }
    put("d3d11grad: end\r\n");
    ExitProcess(42);
}
