/*
 * 画素の段の sin と cos が返す単精度の語。CI の Windows の描画装置の計算の式を合わせるために、色々な大きさの入力の語を通す。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, const void *include, const char *start, const char *target, DWORD flags, DWORD effect, void **code, void **errors);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);
typedef void *(WINAPI *BLOB_DATA)(void *blob);

/* 画素は左上から右へ、二つずつの入力の sin と cos を書く。 */
static const char SOURCE[] =
    "cbuffer C : register(b0) { uint4 v[256]; };"
    "float4 main(float4 at : SV_Position) : SV_Target { uint k = (uint)at.y * 32 + (uint)at.x; uint4 four = v[k / 2];"
    " float2 x = asfloat((k & 1) != 0 ? four.zw : four.xy); float2 s, c; sincos(x, s, c); return float4(s.x, c.x, s.y, c.y); }";

enum { INPUTS = 1024, BLOB_POINTER = 3, BLOB_BYTES = 4 };

static DWORD inputs[INPUTS];

/* 特別な値、2 の冪、円周率の分数の近く、[-10, 10] の値、全ての指数の値。 */
static void made_inputs(void) {
    static const DWORD SPECIAL[16] = {0x00000000, 0x80000000, 0x3f800000, 0xbf800000, 0x7f800000, 0xff800000, 0x7fc00000, 0x00000001,
                                      0x007fffff, 0x00800000, 0x7f7fffff, 0xff7fffff, 0x3f000000, 0xbf000000, 0x40000000, 0x42c80000};
    DWORD seed = 0x12345678u;
    DWORD at = 0;
    DWORD i;
    for (i = 0; i < 16; i++) {
        inputs[at++] = SPECIAL[i];
    }
    for (i = 0; i < 80; i++) {
        inputs[at++] = (127u + 39u - i) << 23;
    }
    /* k * pi / 8 (k = 1..96) の単精度と、その前後。 */
    for (i = 1; i <= 96; i++) {
        union { float value; DWORD word; } made;
        made.value = (float)i * 0.39269908169872414f;
        inputs[at++] = made.word - 1;
        inputs[at++] = made.word;
        inputs[at++] = made.word + 1;
    }
    /* [-10, 10] の値。 */
    while (at < 768) {
        union { float value; DWORD word; } made;
        seed = seed * 1664525u + 1013904223u;
        made.value = (float)(int)(seed >> 8) * (20.0f / 16777216.0f) - 10.0f;
        inputs[at++] = made.word;
    }
    /* 全ての指数の語。 */
    while (at < INPUTS) {
        seed = seed * 1664525u + 1013904223u;
        inputs[at++] = seed;
    }
}

void entry(void) {
    DWORD desc[6] = {INPUTS * 4, USAGE_DEFAULT, BIND_CB, 0, 0, 0};
    INITIAL initial = {inputs, 0, 0};
    void *constants = NULL, *program = NULL, *code = NULL, *errors = NULL;
    TARGET into;
    COMPILE compile;
    HANDLE module;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    module = LoadLibraryA("d3dcompiler_47.dll");
    compile = (COMPILE)GetProcAddress(module, "D3DCompile");
    must("compile", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, "main", "ps_4_0", 0, 0, &code, &errors));
    must("ps", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, SLOT(BLOB_DATA, code, BLOB_POINTER)(code), SLOT(BLOB_SIZE, code, BLOB_BYTES)(code), NULL, &program));
    made_inputs();
    must("constants", DEV(MAKE_DATA, DEVICE3_CREATE_BUFFER)(device, desc, &initial, &constants));
    CTX(SLOTS_CALL, CONTEXT2_PS_SET_CONSTANT_BUFFERS)(context, 0, 1, &constants);
    use(program);
    into = target(32, 16, FLOATS);
    clear(&into, 0, 0, 0, 0);
    whole(0.5f, 0, 0, 1, 1, 0, 0);
    for (i = 0; i < INPUTS; i += 8) {
        put_words(inputs + i, 8);
        put("\r\n");
    }
    show("sincos", &into, 1);
    ExitProcess(42);
}
