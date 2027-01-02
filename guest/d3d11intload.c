/*
 * 整数の形のテクスチャを番地で読む (ld) と大きさの問い。装置は「Microsoft Basic Render Driver」。
*/
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "Texture2D<uint4> u : register(t0); Texture2D<int4> s : register(t1); Texture2DArray<uint4> a : register(t2);\n"
    "struct IN { float4 p : SV_Position; float4 a : TEXCOORD0; };\n"
    "int3 at(IN i) { return int3(int(i.p.x) - 1, int(i.p.y) - 1, 0); }\n"
    "float4 unsigned_(IN i) : SV_Target { return asfloat(u.Load(at(i))); }\n"
    "float4 swizzled_(IN i) : SV_Target { return asfloat(u.Load(at(i), int2(2, 1)).wzyx); }\n"
    "float4 level_(IN i) : SV_Target { return asfloat(u.Load(int3(int(i.p.x) - 1, int(i.p.y) - 1, int(i.p.x) / 3))); }\n"
    "float4 signed_(IN i) : SV_Target { return asfloat(s.Load(at(i))); }\n"
    "float4 array_(IN i) : SV_Target { return asfloat(a.Load(int4(int(i.p.x) - 1, int(i.p.y) - 1, int(i.p.x) / 3 - 1, 0))); }\n"
    "float4 count_(IN i) : SV_Target { uint w, h, n; u.GetDimensions(1, w, h, n); return asfloat(uint4(w, h, n, w + h)); }\n";

static const char *const PIXELS[] = {"unsigned_", "swizzled_", "level_", "signed_", "array_", "count_"};

static COMPILE compile;

static const void *build(const char *entry, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_5_0", 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

void entry(void) {
    /* 符号の無い形と、同じ並びの符号のある形。 */
    static const DWORD FORMATS[][2] = {{3, 4}, {12, 14}, {17, 18}, {25, 32}, {30, 32}, {36, 38}, {42, 43}, {50, 52}, {57, 59}, {62, 64}, {7, 8}};
    static DWORD texels[3 * 512];
    TARGET into;
    void *shaders[6];
    DWORD at, format, size;
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    library = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(library, "D3DCompile");
    for (at = 0; at < MANY(texels); at++) {
        texels[at] = next() ^ (next() << 16);
    }
    for (at = 0; at < MANY(PIXELS); at++) {
        const void *code = build(PIXELS[at], &size);
        shaders[at] = shader(code, size);
    }
    into = target(8, 8, FLOATS);
    for (format = 0; format < MANY(FORMATS); format++) {
        TEXTURE2 lone = {6, 5, 3, 1, 0, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
        TEXTURE2 many = {6, 5, 1, 2, 0, 1, 0, USAGE_DEFAULT, BIND_SRV, 0, 0};
        INITIAL data[3], layers[2];
        void *made[3], *views[3];
        lone.format = FORMATS[format][0];
        many.format = FORMATS[format][0];
        for (at = 0; at < 3; at++) {
            data[at].memory = texels + at * 512;
            data[at].pitch = 96;
            data[at].slice = 0;
        }
        for (at = 0; at < 2; at++) {
            layers[at].memory = texels + (at + 1) * 512;
            layers[at].pitch = 96;
            layers[at].slice = 0;
        }
        made[0] = texture(&lone, data);
        lone.format = FORMATS[format][1];
        made[1] = texture(&lone, data);
        made[2] = texture(&many, layers);
        for (at = 0; at < 3; at++) {
            must("srv", DEV(MAKE_VIEW, DEVICE3_CREATE_SHADER_RESOURCE_VIEW)(device, made[at], NULL, &views[at]));
        }
        CTX(SLOTS_CALL, CONTEXT2_PS_SET_SHADER_RESOURCES)(context, 0, 3, views);
        put_value("format", FORMATS[format][0]);
        done();
        for (at = 0; at < MANY(PIXELS); at++) {
            use(shaders[at]);
            clear(&into, 9, 9, 9, 9);
            whole(0.5f, -0.31f, -0.17f, 1.29f, 1.43f, 0, 0);
            show(PIXELS[at], &into, 0);
        }
    }
    ExitProcess(42);
}
