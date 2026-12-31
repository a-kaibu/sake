/*
 * テクスチャの読み込み (Load、`ld`) と、頂点シェーダーからの標本の答え。形ごとの値、範囲の外、段、枚、奥行き。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);
typedef struct { DWORD width, height, depth, mips, format, usage, bind, cpu, misc; } TEXTURE3;

static const char SOURCE[] =
    "Texture2D<float4> t : register(t0); Texture2DArray<float4> a : register(t1); Texture3D<float4> v : register(t2); SamplerState s : register(s0);\n"
    "static const int3 AT[16] = {\n"
    " int3(0, 0, 0), int3(1, 0, 0), int3(7, 7, 0), int3(8, 0, 0), int3(0, 8, 0), int3(-1, 0, 0), int3(0, -1, 0), int3(3, 5, 0),\n"
    " int3(0, 0, 1), int3(3, 3, 1), int3(4, 0, 1), int3(1, 1, 2), int3(2, 0, 2), int3(0, 0, 3), int3(0, 0, -1), int3(5, 2, 0)};\n"
    "float4 plane_(float4 p : SV_Position) : SV_Target { uint i = uint(p.x) + 4 * uint(p.y); return t.Load(AT[i]); }\n"
    "float4 swizzled_(float4 p : SV_Position) : SV_Target { uint i = uint(p.x) + 4 * uint(p.y); return t.Load(AT[i]).wzyx; }\n"
    "float4 shifted_(float4 p : SV_Position) : SV_Target { uint i = uint(p.x) + 4 * uint(p.y); return t.Load(AT[i], int2(1, -1)); }\n"
    "float4 layers_(float4 p : SV_Position) : SV_Target { uint i = uint(p.x) + 4 * uint(p.y); return a.Load(int4(AT[i].xy, int(i % 4) - 1, AT[i].z)); }\n"
    "float4 volume_(float4 p : SV_Position) : SV_Target { uint i = uint(p.x) + 4 * uint(p.y); return v.Load(int4(AT[i].xy, int(i % 5) - 1, AT[i].z)); }\n"
    "float4 taken_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, float2(p.x * 0.23 - 0.1, p.y * 0.31 - 0.2), p.x * 0.3); }\n"
    "float4 even_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, float2((floor(p.x) * 2 + 1) / 32, 0.5), 0); }\n"
    "float4 uneven_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, float2((floor(p.x) * 2 + 0.75) / 32, 0.375), 0); }\n"
    "float4 between_(float4 p : SV_Position) : SV_Target { return t.SampleLevel(s, float2((floor(p.x) * 2 + 1) / 32, 0.5), 0.5); }\n"
    "struct OUT { float4 place : SV_Position; float4 color : COLOR; };\n"
    "OUT level_(float4 p : POSITION, float4 uv : TEXCOORD0) { OUT o; o.place = p; o.color = t.SampleLevel(s, uv.xy, uv.z); return o; }\n"
    "OUT loaded_(float4 p : POSITION, float4 uv : TEXCOORD0) { OUT o; o.place = p; o.color = t.Load(int3(uv.xy * 8.0, uv.z)); return o; }\n"
    "float4 flat_(OUT i) : SV_Target { return i.color; }\n";

static COMPILE compile;
static DWORD pool[1024];

static const void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static DWORD block_bytes(DWORD format) { return format == 71 ? 8 : 0; }

static DWORD row_bytes(DWORD format, DWORD width) {
    return block_bytes(format) ? (width + 3) / 4 * block_bytes(format) : width * (format == 65 || format == 61 ? 1 : format == 49 || format == 54 ? 2 : format == 10 ? 8 : format == 2 ? 16 : 4);
}

static DWORD rows(DWORD format, DWORD height) { return block_bytes(format) ? (height + 3) / 4 : height; }

/* 大きさ 8x8・段 3・枚 `slices` の、決まった乱数の中身の見え方。 */
static void *filled(DWORD format, DWORD slices) {
    TEXTURE2 desc = {8, 8, 3, slices, format, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[9];
    DWORD at = 0, x, mip, slice;
    void *view = NULL;
    seed = format;
    for (x = 0; x < MANY(pool); x++) {
        pool[x] = next() | next() << 16;
        /* 浮動小数の形は、非数と無限大を混ぜない。 */
        if (format == 2) {
            pool[x] &= 0x3fffffff;
        }
    }
    for (slice = 0; slice < slices; slice++) {
        for (mip = 0; mip < 3; mip++) {
            DWORD edge = 8 >> mip;
            data[slice * 3 + mip].memory = (const unsigned char *)pool + at;
            data[slice * 3 + mip].pitch = row_bytes(format, edge);
            data[slice * 3 + mip].slice = row_bytes(format, edge) * rows(format, edge);
            at += data[slice * 3 + mip].slice;
        }
    }
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture(&desc, data), NULL, &view));
    return view;
}

static void *volume(void) {
    TEXTURE3 desc = {8, 8, 4, 3, 28, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[3];
    DWORD at = 0, mip;
    void *memory = NULL, *view = NULL;
    for (mip = 0; mip < 3; mip++) {
        DWORD edge = 8 >> mip, deep = 4 >> mip;
        data[mip].memory = pool + at;
        data[mip].pitch = edge * 4;
        data[mip].slice = edge * edge * 4;
        at += edge * edge * deep;
    }
    must("texture3d", DEV(MAKE_DATA, DEVICE3_CREATE_TEXTURE_3D)(device, &desc, data, &memory));
    must("srv3d", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, memory, NULL, &view));
    return view;
}

static void resources(void *plane, void *array, void *deep) {
    void *views[3] = {plane, array, deep};
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 3, views);
}

/* 大きさ 32x2・段 2 の単精度。段 0 の i 番目の 2x2 は、i のビットが立つ角が非数で、仮数は角と要素ごとに違う。
 * 段 1 の i 番目は、i が奇数なら非数。 */
static void *scattered(void) {
    TEXTURE2 desc = {32, 2, 2, 1, 2, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
    INITIAL data[2];
    void *view = NULL;
    DWORD x, row, part;
    for (row = 0; row < 2; row++) {
        for (x = 0; x < 32; x++) {
            DWORD corner_at = row * 2 + x % 2;
            for (part = 0; part < 4; part++) {
                pool[(row * 32 + x) * 4 + part] = x / 2 >> corner_at & 1 ? 0x7fc00000 | (corner_at + 1) << 8 | part : 0x3f800000 + (corner_at << 20);
            }
        }
    }
    for (x = 0; x < 16; x++) {
        for (part = 0; part < 4; part++) {
            pool[256 + x * 4 + part] = x & 1 ? 0x7fc00900 | part : 0x40000000;
        }
    }
    data[0].memory = pool;
    data[0].pitch = 32 * 16;
    data[0].slice = 32 * 2 * 16;
    data[1].memory = pool + 256;
    data[1].pitch = 16 * 16;
    data[1].slice = 16 * 16;
    must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, texture(&desc, data), NULL, &view));
    return view;
}

void entry(void) {
    static const DWORD FORMATS[] = {28, 87, 29, 41, 10, 49, 65, 61, 71, 26, 2};
    static const char *const NAMES[] = {"rgba8", "bgra8", "srgb", "r32f", "rgba16f", "rg8", "a8", "r8", "bc1", "r11g11b10f", "rgba32f"};
    static const char *const PLANE[] = {"plane_", "swizzled_", "shifted_"};
    static const char *const VERTEX_NAMES[] = {"level_", "loaded_"};
    static DWORD SAMPLER[13] = {0, 1, 1, 1, 0, 1, 1, 0, 0, 0, 0, 0, 0x7f7fffff};
    static const DWORD FILTERS[] = {0, 0x15};
    void *pixels[5], *flat, *vertex_shaders[2], *samplers[2], *taken;
    TARGET to;
    HANDLE module;
    const void *code;
    DWORD size, format, which, x, filter;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11fetch: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    for (which = 0; which < 5; which++) {
        static const char *const ENTRIES[] = {"plane_", "swizzled_", "shifted_", "layers_", "volume_"};
        code = build(ENTRIES[which], "ps_4_0", &size);
        pixels[which] = shader(code, size);
    }
    code = build("taken_", "ps_4_0", &size);
    taken = shader(code, size);
    SAMPLER[0] = 0x15;
    must("sampler", DEV(MAKE, DEVICE3_CREATE_SAMPLER_STATE)(device, SAMPLER, &samplers[1]));
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_SAMPLERS)(context, 0, 1, &samplers[1]);
    to = target(4, 4, 2);
    for (format = 0; format < MANY(FORMATS); format++) {
        resources(filled(FORMATS[format], 1), NULL, NULL);
        put(NAMES[format]);
        done();
        for (which = 0; which < (format == 0 ? 3 : 1); which++) {
            clear(&to, 7, 7, 7, 7);
            use(pixels[which]);
            whole(0.5f, 0, 0, 1, 1, 0, 0);
            show(PLANE[which], &to, 1);
        }
        clear(&to, 7, 7, 7, 7);
        use(taken);
        whole(0.5f, 0, 0, 1, 1, 0, 0);
        show("taken", &to, 1);
    }
    resources(NULL, NULL, NULL);
    clear(&to, 7, 7, 7, 7);
    use(pixels[0]);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("unbound", &to, 1);
    resources(scattered(), NULL, NULL);
    drop(&to);
    to = target(16, 1, 2);
    for (which = 0; which < 3; which++) {
        static const char *const ENTRIES[] = {"even_", "uneven_", "between_"};
        code = build(ENTRIES[which], "ps_4_0", &size);
        clear(&to, 7, 7, 7, 7);
        use(shader(code, size));
        whole(0.5f, 0, 0, 1, 1, 0, 0);
        show(ENTRIES[which], &to, 1);
    }
    drop(&to);
    to = target(4, 4, 2);
    resources(filled(28, 1), filled(28, 2), volume());
    for (which = 3; which < 5; which++) {
        clear(&to, 7, 7, 7, 7);
        use(pixels[which]);
        whole(0.5f, 0, 0, 1, 1, 0, 0);
        show(which == 3 ? "layers" : "volume", &to, 1);
    }
    /* 頂点シェーダー。4x2 の画素の一つずつを、六つの頂点が同じ座標を持つ四角で塗る。 */
    drop(&to);
    to = target(4, 2, 2);
    code = build("flat_", "ps_4_0", &size);
    flat = shader(code, size);
    for (which = 0; which < 2; which++) {
        code = build(VERTEX_NAMES[which], "vs_4_0", &size);
        must("vs", DEV(MAKE_SHADER, DEVICE3_CREATE_VERTEX_SHADER)(device, code, size, NULL, &vertex_shaders[which]));
    }
    for (filter = 0; filter < 2; filter++) {
        SAMPLER[0] = FILTERS[filter];
        must("sampler", DEV(MAKE, DEVICE3_CREATE_SAMPLER_STATE)(device, SAMPLER, &samplers[filter]));
    }
    {
        void *view = filled(28, 1);
        CTX(SLOTS_CALL, CONTEXT2_VS_SET_SHADER_RESOURCES)(context, 0, 1, &view);
    }
    use(flat);
    for (filter = 0; filter < 2; filter++) {
        CTX(SLOTS_CALL, CONTEXT2_VS_SET_SAMPLERS)(context, 0, 1, &samplers[filter]);
        for (which = 0; which < 2; which++) {
            CTX(SHADER_CALL, CONTEXT2_VS_SET_SHADER)(context, vertex_shaders[which], NULL, 0);
            clear(&to, 7, 7, 7, 7);
            for (x = 0; x < 8; x++) {
                static const float CORNERS[6][2] = {{0, 0}, {1, 0}, {0, 1}, {0, 1}, {1, 0}, {1, 1}};
                float u = 0.07f + 0.13f * (float)x, v = 0.93f - 0.11f * (float)x, level = 0.3f * (float)x;
                DWORD at;
                for (at = 0; at < 6; at++) {
                    float left = (float)(x % 4) + CORNERS[at][0], top = (float)(x / 4) + CORNERS[at][1];
                    corner(at, left / 2.0f - 1.0f, 1.0f - top, 0.5f, 1, u, v, level, 0);
                }
                draw(6);
            }
            show(which == 0 ? "vertex_level" : "vertex_load", &to, 1);
        }
    }
    put("d3d11fetch: end\r\n");
    ExitProcess(42);
}
