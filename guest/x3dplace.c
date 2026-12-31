/*
 * X3DAudioInitialize のハンドルと、X3DAudioCalculate の話者の配置ごとの音の振り分け。x3daudio1_7.dll (x87 で計算する) と xaudio2_9.dll
 * (SSE2 で計算する) は最後の桁が違うことがある。発音体は聴き手の周りの格子の上に置く。
 */
#include "x3d.h"

static const DWORD masks[] = {3, 0xB, 4, 7, 0x107, 0x33, 0x3F, 0x63F, 0xFF, 0x60F, 0x37, 0x10F};

static void handles_of(void) {
    static const DWORD odd[] = {0, 1, 2, 3, 4, 7, 8, 0xB, 0xC, 0x33, 0x37, 0x3F, 0x60F, 0x63F, 0xFF, 0x107, 0x10F, 0x603, 0x30, 0x600, 0x3FFFF, 0x2D63F};
    static const DWORD speeds[] = {0x43ABC000, 0x3F800000, 0x00800000, 0, 0xBF800000, 0x7FC00000, 0x7F800000};
    DWORD i;
    int k;
    for (i = 0; i < sizeof odd / 4 + sizeof speeds / 4; i++) {
        union {
            DWORD bits;
            float number;
        } speed;
        DWORD mask = i < sizeof odd / 4 ? odd[i] : 3;
        speed.bits = i < sizeof odd / 4 ? 0x43ABC000 : speeds[i - sizeof odd / 4];
        put("init");
        hex(mask);
        hex(speed.bits);
        for (k = 0; k < 2; k++) {
            DWORD handle[6];
            DWORD j;
            int got;
            fill(handle, 6);
            got = initialize[k](mask, speed.number, handle);
            put(" |");
            /* 1.7 版の関数は値を返さない。 */
            if (k == 1) {
                hex((DWORD)got);
            }
            for (j = 0; j < 6; j++) {
                hex(handle[j]);
            }
        }
        put("\r\n");
    }
}

/* DLL を読み込んだ後の最後のエラーと、xaudio2_8.dll の関数の答え。 */
static void loads(void) {
    static const char *const names[] = {"x3daudio1_7.dll", "xaudio2_8.dll", "xaudio2_9.dll"};
    INITIALIZE eighth = NULL;
    CALCULATE calculated = NULL;
    SETTINGS settings;
    DWORD matrix[2] = {0, 0};
    DWORD handle[6];
    DWORD i;
    for (i = 0; i < 3; i++) {
        HANDLE module;
        SetLastError(1234);
        module = LoadLibraryA(names[i]);
        put(names[i]);
        hex(GetLastError());
        put(module == NULL ? " missing\r\n" : " loaded\r\n");
        if (i == 1) {
            eighth = (INITIALIZE)GetProcAddress(module, "X3DAudioInitialize");
            calculated = (CALCULATE)GetProcAddress(module, "X3DAudioCalculate");
        }
    }
    fill(handle, 6);
    put("eighth");
    hex((DWORD)eighth(3, 343.5f, handle));
    for (i = 0; i < 6; i++) {
        hex(handle[i]);
    }
    reset();
    place(-2, 0, 1);
    settings.matrix = matrix;
    settings.delays = NULL;
    settings.from = 1;
    settings.to = 2;
    calculated(handle, &listener, &emitter, 1, &settings);
    put(" m");
    hex(matrix[0]);
    hex(matrix[1]);
    put("\r\n");
}

void __cdecl entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    loads();
    begin("x3dplace");
    handles_of();
    for (i = 0; i < sizeof masks / 4; i++) {
        put("mask");
        hex(masks[i]);
        put("\r\n");
        reset();
        speakers(masks[i], 343.5f);
        emitter.scaler = 100;
        grid("pan", 3, 1, 0, 1);
        sums_of("wide", i < 8 ? 5 : 3, 1, 0, 1);
        sums_of("zerocenter", 1, 1, 0, 0x10001);
        /* x64 の DLL は、低音の話者の無い配置に REDIRECT_TO_LFE を渡すと落ちる。 */
        if (sizeof(void *) == 4 || (masks[i] & 8) != 0) {
            sums_of("lfe", 1, 1, 0, 0x20001);
        }
        sums_of("high", 2, 1, 1, 1);
        sums_of("steep", 1, 1, 7, 1);
        emitter.inner_radius = 3;
        sums_of("inner", 4, 1, 0, 1);
        emitter.inner_angle = PI / 4;
        sums_of("inner.angle", 4, 1, 0, 1);
        emitter.inner_angle = PI / 2;
        emitter.inner_radius = 2;
        sums_of("inner.half", 3, 0.5f, 0, 1);
        emitter.inner_angle = 0;
        emitter.inner_radius = 0;
        emitter.scaler = 1;
        sums_of("near", 4, 0.25f, 0, 1);
    }
    finish("x3dplace");
}
