/*
 * Direct3D 11 の キューブと 3D のテクスチャの sample_b と sample_d の答え。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "TextureCube<float4> c : register(t0); Texture3D<float4> v : register(t1); SamplerState s : register(s0);\n"
    "float3 around(float4 p) { return float3((p.x - 8.0) / 6.0, 1.0 - abs(p.x - 8.0) / 9.0, (p.y - 2.0) / 3.0); }\n"
    "float3 inside(float4 p) { return float3(p.x * 0.09375 - 0.25, p.y * 0.21875 + 0.0625, p.x * 0.046875 + 0.125); }\n"
    "float4 cubebias_(float4 p : SV_Position) : SV_Target { return c.SampleBias(s, around(p), (p.x - 8.0) * 0.25); }\n"
    "float4 cubegrad_(float4 p : SV_Position) : SV_Target { float a = exp2((p.x - 8.0) * 0.375) / 8.0; return c.SampleGrad(s, around(p), float3(a, a * 0.25, 0), float3(0, p.y / 32.0, a * 0.5)); }\n"
    "float4 volbias_(float4 p : SV_Position) : SV_Target { return v.SampleBias(s, inside(p) * 1.5, (p.x - 8.0) * 0.25); }\n"
    "float4 volgrad_(float4 p : SV_Position) : SV_Target { float a = exp2((p.x - 8.0) * 0.375) / 8.0; return v.SampleGrad(s, inside(p), float3(a, a * 0.25, 0), float3(0, p.y / 32.0, a * 0.75)); }\n";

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

typedef struct { DWORD width, height, depth, mips, format, usage, bind, cpu, misc; } TEXTURE3;

void entry(void) {
    static DWORD faces[6][64 + 16 + 4 + 1], solid[512 + 64 + 8 + 1];
    static const char *const SHADERS[] = {"cubebias_", "cubegrad_", "volbias_", "volgrad_"};
    static const struct { const char *name; DWORD filter, anisotropy; } ROUNDS[] = {{"trilinear", 0x15, 1}, {"aniso4", 0x55, 4}};
    TEXTURE2 cube = {8, 8, 4, 6, 28, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 4};
    TEXTURE3 volume = {8, 8, 8, 4, 28, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL sides[24], deep[4];
    void *views[2] = {NULL, NULL}, *shaders[4], *code, *memory = NULL;
    DWORD size, x, mip, face, at, round, which;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11gradshape: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    for (face = 0; face < 6; face++) {
        for (at = 0, mip = 0; mip < 4; mip++) {
            DWORD edge = 8 >> mip;
            for (x = 0; x < edge * edge; x++) {
                faces[face][at + x] = next() | (next() << 24);
            }
            sides[face * 4 + mip].memory = faces[face] + at;
            sides[face * 4 + mip].pitch = edge * 4;
            sides[face * 4 + mip].slice = 0;
            at += edge * edge;
        }
    }
    for (at = 0, mip = 0; mip < 4; mip++) {
        DWORD edge = 8 >> mip;
        for (x = 0; x < edge * edge * edge; x++) {
            solid[at + x] = next() | (next() << 24);
        }
        deep[mip].memory = solid + at;
        deep[mip].pitch = edge * 4;
        deep[mip].slice = edge * edge * 4;
        at += edge * edge * edge;
    }
    must("cube", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture(&cube, sides), NULL, &views[0]));
    must("volume", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_3D)(device, &volume, deep, &memory));
    must("volume view", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &views[1]));
    for (which = 0; which < 4; which++) {
        code = build(SHADERS[which], &size);
        must(SHADERS[which], DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &shaders[which]));
    }
    into = target(16, 4, 28);
    wide = target(16, 4, 2);
    for (round = 0; round < 2; round++) {
        void *sampler = sampler_of(ROUNDS[round].filter, ROUNDS[round].anisotropy, 0, 0, 1000.0f);
        put(ROUNDS[round].name);
        done();
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 1, 1, &views[1]);
        for (which = 0; which < 4; which++) {
            looked(SHADERS[which], shaders[which], views[0], sampler);
            looked_into(SHADERS[which], &wide, shaders[which], views[0], sampler);
        }
    }
    put("d3d11gradshape: end\r\n");
    ExitProcess(42);
}
