/*
 * 標本が一つの描く先での、アルファから覆いを作る混ぜの状態 (AlphaToCoverageEnable) の答え。装置は「Microsoft Basic Render Driver」。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);
typedef struct { DWORD width, height, depth, mips, format, usage, bind, cpu, misc; } TEXTURE3;

static const char SOURCE[] =
    "float4 ramp_(float4 p : SV_Position) : SV_Target { return float4(1, 0.5, 0.25, (floor(p.x) + 32 * floor(p.y)) / 255); }\n"
    "float4 given_(float4 p : SV_Position, float4 uv : TEXCOORD0) : SV_Target { return float4(0.5, 0.25, 1, uv.z); }\n"
    "struct TWO { float4 first : SV_Target0; float4 second : SV_Target1; };\n"
    "TWO two_(float4 p : SV_Position, float4 uv : TEXCOORD0) { TWO o; o.first = float4(1, 0, 0, uv.z); o.second = float4(0, 1, 0, uv.w); return o; }\n";

static COMPILE compile;

static const void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must(entry, compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static void paint(void *state, DWORD mask) {
    static const float FACTOR[4] = {0, 0, 0, 0};
    CTX(BLEND_CALL, CONTEXT2_OM_SET_BLEND_STATE)(context, state, FACTOR, mask);
}

/* 32x32 の描く先の、書かれた画素を行ごとのビットで書く。 */
static void bits(const char *name, TARGET *from) {
    TEXTURE2 copy = from->desc;
    MAPPED mapped;
    DWORD x, y;
    void *read;
    copy.usage = USAGE_STAGING;
    copy.bind = 0;
    copy.cpu = CPU_READ;
    read = texture(&copy, NULL);
    CTX(PAIR_CALL, CONTEXT2_COPY_RESOURCE)(context, read, from->memory);
    must("map", CTX(MAP_CALL, CONTEXT2_MAP)(context, read, 0, 1, 0, &mapped));
    put(name);
    for (y = 0; y < 32; y++) {
        const DWORD *row = (const DWORD *)((const unsigned char *)mapped.data + y * mapped.row);
        DWORD word = 0;
        for (x = 0; x < 32; x++) {
            word |= (DWORD)(row[x] != 0) << x;
        }
        put(" ");
        put_hex(word);
    }
    done();
    CTX(UNMAP_CALL, CONTEXT2_UNMAP)(context, read, 0);
    release(read);
}

void entry(void) {
    static const DWORD VALUES[] = {0, 0x3dcccccd, 0x3e75c28f, 0x3e800000, 0x3e851eb8, 0x3efae148, 0x3f000000, 0x3f028f5c, 0x3f400000, 0x3f7fbe77, 0x3f800000, 0x40000000, 0xbf800000, 0x7fc00000, 0x7f800000};
    static DWORD desc[66];
    void *ramp, *given, *two, *cover, *blended, *views[2];
    TARGET to, other;
    HANDLE module;
    const void *code;
    DWORD size, at, x;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11a2c: start\r\n");
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    code = build("ramp_", "ps_4_0", &size);
    ramp = shader(code, size);
    code = build("given_", "ps_4_0", &size);
    given = shader(code, size);
    code = build("two_", "ps_4_0", &size);
    two = shader(code, size);
    desc[0] = 1;
    for (x = 0; x < 8; x++) {
        desc[2 + x * 8 + 1] = 2;
        desc[2 + x * 8 + 2] = 1;
        desc[2 + x * 8 + 3] = 1;
        desc[2 + x * 8 + 4] = 2;
        desc[2 + x * 8 + 5] = 1;
        desc[2 + x * 8 + 6] = 1;
        desc[2 + x * 8 + 7] = 15;
    }
    cover = state(DEVICE3_CREATE_BLEND_STATE, desc);
    /* 色の混ぜと組み合わせる: 出る色に入るアルファを掛ける。 */
    desc[2] = 1;
    desc[3] = 5;
    desc[4] = 6;
    blended = state(DEVICE3_CREATE_BLEND_STATE, desc);
    to = target(32, 8, 28);
    clear(&to, 0, 0, 0, 0);
    paint(cover, 0xffffffffu);
    use(ramp);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("ramp", &to, 1);
    paint(NULL, 0xffffffffu);
    use(given);
    whole(0.7f, 0, 0, 1, 1, 0.125f, 0);
    show("ramp_depth", &to, 1);
    clear(&to, 0.5f, 0.5f, 0.5f, 0.5f);
    paint(blended, 0xffffffffu);
    use(ramp);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("ramp_blended", &to, 1);
    clear(&to, 0, 0, 0, 0);
    paint(cover, 0);
    use(ramp);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    show("ramp_masked", &to, 1);
    drop(&to);
    to = target(4, 4, 28);
    for (at = 0; at < MANY(VALUES); at++) {
        union { DWORD word; float value; } given_alpha;
        given_alpha.word = VALUES[at];
        clear(&to, 0, 0, 0, 0);
        paint(cover, 0xffffffffu);
        use(given);
        whole(0.5f, 0, 0, 1, 1, given_alpha.value, 0);
        show("value", &to, 1);
    }
    /* 二つの描く先: 覆いは番号 0 のアルファで決まるかを見る。 */
    other = target(4, 4, 28);
    views[0] = to.view;
    views[1] = other.view;
    CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 2, views, NULL);
    for (at = 0; at < 2; at++) {
        clear(&to, 0, 0, 0, 0);
        clear(&other, 0, 0, 0, 0);
        paint(cover, 0xffffffffu);
        use(two);
        whole(0.5f, 0, 0, 1, 1, at ? 1.0f : 0.0f, at ? 0.0f : 1.0f);
        show("first", &to, 1);
        show("second", &other, 1);
    }
    drop(&other);
    drop(&to);
    to = target(32, 32, 28);
    for (x = 0; x < 64 * 3; x++) {
        union { float value; DWORD word; } edge;
        edge.value = (float)(67 + 6 * (x / 3)) / 512.0f;
        edge.word += x % 3 - 1;
        clear(&to, 0, 0, 0, 0);
        paint(cover, 0xffffffffu);
        use(given);
        whole(0.5f, 0, 0, 1, 1, edge.value, 0);
        bits("sweep", &to);
    }
    put("d3d11a2c: end\r\n");
    ExitProcess(42);
}
