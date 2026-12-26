/*
 * Direct3D 11 のシェーダーの整数の掛け算・足し合わせ・割り算・大小の答え: 端の値の語を画素シェーダーに渡して、
 * 結果の語をそのまま読む (0 で割る、最小の数を -1 で割る、桁あふれを含む)。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "struct O { float4 pos : SV_Position; nointerpolation uint4 a : A; nointerpolation uint4 b : B; };\n"
    "O vs(float4 p : POSITION, float4 a : TEXCOORD0, float4 b : TEXCOORD1) {\n"
    "    O o; o.pos = p; o.a = asuint(a); o.b = asuint(b); return o; }\n"
    "float4 mul_(O o) : SV_Target { return asfloat(o.a * o.b); }\n"
    "float4 mad_(O o) : SV_Target { return asfloat(o.a * o.b + o.a.yzwx); }\n"
    "float4 sub_(O o) : SV_Target { return asfloat(o.a - o.b * 3u); }\n"
    "float4 div_(O o) : SV_Target { return asfloat(o.a / o.b); }\n"
    "float4 rem_(O o) : SV_Target { return asfloat(o.a % o.b); }\n"
    "float4 max_(O o) : SV_Target { return asfloat(max(o.a, o.b)); }\n"
    "float4 min_(O o) : SV_Target { return asfloat(min(o.a, o.b)); }\n"
    "float4 sdiv_(O o) : SV_Target { return asfloat((int4)o.a / (int4)o.b); }\n"
    "float4 srem_(O o) : SV_Target { return asfloat((int4)o.a % (int4)o.b); }\n";

static const char *const ENTRIES[] = {"mul_", "mad_", "sub_", "div_", "rem_", "max_", "min_", "sdiv_", "srem_"};
enum { SHADERS = 9, SETS = 3 };

static const DWORD VALUES[SETS][2][4] = {
    {{0, 1, 0xFFFFFFFFu, 0x80000000u}, {0, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFFFFFFFFu}},
    {{7, 100, 0x7FFFFFFFu, 0xFFFFFFF9u}, {3, 0xFFFFFFFDu, 2, 2}},
    {{0x12345678u, 0xDEADBEEFu, 65536, 0x80000001u}, {0x9ABCDEF0u, 0, 65536, 0x80000001u}},
};

static COMPILE compile;

static void *build(const char *entry, const char *target, DWORD *size) {
    void *code = NULL, *errors = NULL;
    must("compile", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, entry, target, 0, 0, &code, &errors));
    *size = SLOT(BLOB_SIZE, code, 4)(code);
    return SLOT(BLOB_DATA, code, 3)(code);
}

static TARGET into;

static void quad(const DWORD (*values)[4]) {
    static const float PLACES[6][2] = {{-1, 1}, {1, 1}, {-1, -1}, {-1, -1}, {1, 1}, {1, -1}};
    DWORD at, part;
    for (at = 0; at < 6; at++) {
        DWORD *words = (DWORD *)&corners[at];
        corner(at, PLACES[at][0], PLACES[at][1], 0.5f, 1, 0, 0, 0, 0);
        for (part = 0; part < 4; part++) {
            words[4 + part] = values[0][part];
            words[8 + part] = values[1][part];
        }
    }
    draw(6);
}

void entry(void) {
    static const ELEMENT ELEMENTS[] = {{"POSITION", 0, FLOATS, 0, 0, 0, 0}, {"TEXCOORD", 0, FLOATS, 0, 16, 0, 0}, {"TEXCOORD", 1, FLOATS, 0, 32, 0, 0}};
    void *vs = NULL, *ps, *own = NULL, *code;
    DWORD size, at, set;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    code = build("vs", "vs_4_0", &size);
    must("vs", DEV(MAKE_SHADER, DEVICE3_CREATE_VERTEX_SHADER)(device, code, size, NULL, &vs));
    must("layout", DEV(MAKE_LAYOUT, DEVICE3_CREATE_INPUT_LAYOUT)(device, ELEMENTS, 3, code, size, &own));
    CTX(ONE_CALL, CONTEXT2_IA_SET_INPUT_LAYOUT)(context, own);
    CTX(SHADER_CALL, CONTEXT2_VS_SET_SHADER)(context, vs, NULL, 0);
    into = target(1, 1, FLOATS);
    for (at = 0; at < SHADERS; at++) {
        ps = NULL;
        code = build(ENTRIES[at], "ps_4_0", &size);
        must("ps", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, code, size, NULL, &ps));
        use(ps);
        for (set = 0; set < SETS; set++) {
            clear(&into, 0, 0, 0, 0);
            quad(VALUES[set]);
            show(ENTRIES[at], &into, 1);
        }
    }
    ExitProcess(42);
}
