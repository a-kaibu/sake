/*
 * 整数の形の描く先への描画 (符号の有無、形より広い値、混ぜ方と書く覆いの指定)。装置は「Microsoft Basic Render Driver」。
*/
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "static const uint V[16] = {0, 1, 2, 127, 128, 255, 256, 1023, 32767, 32768, 65535, 65536, 0x7FFFFFFF, 0x80000000, 0xFFFFFF7F, 0xFFFFFFFF};\n"
    "struct IN { float4 p : SV_Position; float4 a : TEXCOORD0; };\n"
    "uint at(IN i) { return uint(i.p.x) + uint(i.p.y) * 8; }\n"
    "uint4 values(uint k) { return uint4(V[k % 16], V[(k + 5) % 16], V[(k + 9) % 16], V[(k + 14) % 16]); }\n"
    "uint4 unsigned_(IN i) : SV_Target { return values(at(i)); }\n"
    "int4 signed_(IN i) : SV_Target { return asint(values(at(i))); }\n"
    "uint one_(IN i) : SV_Target { return values(at(i)).x; }\n"
    "struct OUT { uint4 a : SV_Target0; int2 b : SV_Target1; };\n"
    "OUT both_(IN i) { OUT o; o.a = values(at(i)); o.b = asint(values(at(i) + 3)).xy; return o; }\n";

static const char *const PIXELS[] = {"unsigned_", "signed_", "one_", "both_"};
/* 形と、そこへ書くシェーダー。 */
static const DWORD FORMATS[][2] = {{3, 0}, {4, 1}, {7, 0}, {8, 1}, {12, 0}, {14, 1}, {17, 0}, {18, 1}, {25, 0}, {30, 0}, {32, 1}, {36, 0}, {38, 1}, {42, 2}, {43, 1}, {50, 0}, {52, 1}, {57, 0}, {59, 1}, {62, 0}, {64, 1}};

static COMPILE compile;

static const void *build(const char *entry, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, "ps_4_0", 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

/* 描く先の形の一画素のバイト数。 */
static DWORD texel_size(DWORD format) {
    if (format <= 4) {
        return 16;
    }
    if (format <= 8) {
        return 12;
    }
    if (format <= 18) {
        return 8;
    }
    if (format >= 60) {
        return 1;
    }
    return format >= 48 ? 2 : 4;
}

static void show_target(const char *name, TARGET *from, DWORD raw) {
    const TEXTURE2 *desc = &from->desc;
    void *memory = from->memory;
    TEXTURE2 copy = *desc;
    MAPPED mapped;
    DWORD x, y, hash = 2166136261u, words = desc->width * texel_size(desc->format) / 4;
    void *read;
    copy.usage = USAGE_STAGING;
    copy.bind = 0;
    copy.cpu = CPU_READ;
    read = texture(&copy, NULL);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, read, memory);
    must("map", CTX(MAP_CALL, CONTEXT2_MAP)(context, read, 0, 1, 0, &mapped));
    put(name);
    for (y = 0; y < desc->height; y++) {
        const DWORD *row = (const DWORD *)((const unsigned char *)mapped.data + y * mapped.row);
        if (raw) {
            put("\r\n ");
        }
        for (x = 0; x < words; x++) {
            hash = (hash ^ row[x]) * 16777619u;
            if (raw) {
                put(" ");
                put_hex(row[x]);
            }
        }
    }
    put_value("hash", hash);
    done();
    CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, read, 0);
    release(read);
}

void entry(void) {
    /* 混ぜない、混ぜる指定、赤と青だけ書く、の三つ。 */
    static const DWORD BLENDS[][2] = {{0, 15}, {1, 15}, {0, 5}};
    void *shaders[4], *states[3];
    TARGET into, second;
    DWORD at, format, mode, size;
    HANDLE library;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    library = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(library, "D3DCompile");
    for (at = 0; at < MANY(PIXELS); at++) {
        const void *code = build(PIXELS[at], &size);
        shaders[at] = shader(code, size);
    }
    for (mode = 0; mode < MANY(BLENDS); mode++) {
        DWORD desc[2 + 8 * 8];
        desc[0] = 0;
        desc[1] = 0;
        for (at = 0; at < 8; at++) {
            DWORD *own = desc + 2 + 8 * at;
            own[0] = BLENDS[mode][0];
            own[1] = 2;
            own[2] = 2;
            own[3] = 1;
            own[4] = 2;
            own[5] = 2;
            own[6] = 1;
            own[7] = BLENDS[mode][1];
        }
        states[mode] = state(DEVICE3_CREATE_BLEND_STATE, desc);
    }
    for (format = 0; format < MANY(FORMATS); format++) {
        into = target(8, 8, FORMATS[format][0]);
        put_value("format", FORMATS[format][0]);
        done();
        for (mode = 0; mode < MANY(BLENDS); mode++) {
            CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, states[mode], NULL, 0xFFFFFFFF);
            use(shaders[FORMATS[format][1]]);
            clear(&into, 9.5f, 2, 70000, 1);
            whole(0.5f, -0.31f, -0.17f, 1.29f, 1.43f, 0, 0);
            show_target(PIXELS[FORMATS[format][1]], &into, 1);
        }
        drop(&into);
    }
    CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, NULL, NULL, 0xFFFFFFFF);
    second = target(8, 8, 18);
    into = target(8, 8, 12);
    {
        void *views[2] = {into.view, second.view};
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 2, views, into.deep_view);
    }
    use(shaders[3]);
    clear(&into, 9, 9, 9, 9);
    whole(0.5f, -0.31f, -0.17f, 1.29f, 1.43f, 0, 0);
    show_target("first", &into, 1);
    show_target("second", &second, 1);
    ExitProcess(42);
}
