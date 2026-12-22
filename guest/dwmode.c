/*
 * DirectWrite の書体の実体の、勧める描画の方法 (IDWriteFontFace::GetRecommendedRenderingMode)。MS Gothic の普通の書体で確かめる。
 *
 * - em.*: 画素の比と測り方ごとの、方法の変わる大きさ。
 * - near.*: gasp の行の境 (9・20 画素) と、輪郭で描く境 (100 画素) と、大きい整数の周りの、丸め方を分ける大きさ。
 * - param.*: 描画の設定の方法 0 から 6 ごとの答え。
 * - bad.*: 0・負・NaN・無限大の大きさと比、知らない測り方、NULL の設定と出力先。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *MODEFN)(void *self, DWORD em, DWORD ratio, DWORD measuring, void *params, DWORD *mode);
typedef HRESULT(WINAPI *CUSTOMFN)(void *self, DWORD gamma, DWORD contrast, DWORD level, DWORD geometry, DWORD mode, void **params);

typedef struct {
    DWORD em;
    DWORD ratio;
    DWORD measuring;
} Asked;

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static void *face;
static void *params;

static void mode(const char *name, DWORD em, DWORD ratio, DWORD measuring) {
    DWORD got = MARK;
    HRESULT hr = SLOT(face, 15, MODEFN)(face, em, ratio, measuring, params, &got);
    add(name);
    add(" ");
    add_hex(em, 8);
    add(" ");
    add_hex(ratio, 8);
    add_field(" ", measuring);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" mode=", got);
    flush();
}
static void null_mode(void) {
    result("null mode", SLOT(face, 15, MODEFN)(face, 0x41400000u, F_ONE, 0, params, NULL));
}

static const Asked SIZES[] = {
        {0x3f800000u, 0x3f800000u, 0u}, {0x41200000u, 0x3f800000u, 0u}, {0x41a80000u, 0x3f800000u, 0u}, {0x42c80000u, 0x3f800000u, 0u},
        {0x3f800000u, 0x3f800000u, 1u}, {0x42c80000u, 0x3f800000u, 1u}, {0x3f800000u, 0x3f800000u, 2u}, {0x42c80000u, 0x3f800000u, 2u},
        {0x3f800000u, 0x3fc00000u, 0u}, {0x40e00000u, 0x3fc00000u, 0u}, {0x41600000u, 0x3fc00000u, 0u}, {0x42860000u, 0x3fc00000u, 0u},
        {0x3f800000u, 0x3fc00000u, 1u}, {0x42860000u, 0x3fc00000u, 1u}, {0x3f800000u, 0x3fc00000u, 2u}, {0x42860000u, 0x3fc00000u, 2u},
        {0x3f800000u, 0x40000000u, 0u}, {0x40a00000u, 0x40000000u, 0u}, {0x41300000u, 0x40000000u, 0u}, {0x42480000u, 0x40000000u, 0u},
        {0x3f800000u, 0x40000000u, 1u}, {0x42480000u, 0x40000000u, 1u}, {0x3f800000u, 0x40000000u, 2u}, {0x42480000u, 0x40000000u, 2u},
        {0x3f800000u, 0x3f000000u, 0u}, {0x41980000u, 0x3f000000u, 0u}, {0x42240000u, 0x3f000000u, 0u}, {0x43480000u, 0x3f000000u, 0u},
        {0x3f800000u, 0x3f000000u, 1u}, {0x43480000u, 0x3f000000u, 1u}, {0x3f800000u, 0x3f000000u, 2u}, {0x43480000u, 0x3f000000u, 2u},
        {0x3f800000u, 0x3fa00000u, 0u}, {0x41000000u, 0x3fa00000u, 0u}, {0x41880000u, 0x3fa00000u, 0u}, {0x42a00000u, 0x3fa00000u, 0u},
        {0x3f800000u, 0x3fa00000u, 1u}, {0x42a00000u, 0x3fa00000u, 1u}, {0x3f800000u, 0x3fa00000u, 2u}, {0x42a00000u, 0x3fa00000u, 2u},
};
static const DWORD NEAR[] = {
        0x40ffffffu, 0x41000000u, 0x41000001u, 0x41040000u, 0x41080000u, 0x41080000u, 0x41080001u, 0x410c0000u,
        0x410fffffu, 0x41100000u, 0x41100001u, 0x41140000u, 0x41180000u, 0x41180000u, 0x41180001u, 0x411c0000u,
        0x411fffffu, 0x41200000u, 0x41200001u, 0x41240000u, 0x41280000u, 0x41280000u, 0x41280001u, 0x412c0000u,
        0x419fffffu, 0x41a00000u, 0x41a00001u, 0x41a20000u, 0x41a40000u, 0x41a40000u, 0x41a40000u, 0x41a60000u,
        0x41a7ffffu, 0x41a80000u, 0x41a80001u, 0x41aa0000u, 0x41ac0000u, 0x41ac0000u, 0x41ac0000u, 0x41ae0000u,
        0x41afffffu, 0x41b00000u, 0x41b00001u, 0x41b20000u, 0x41b40000u, 0x41b40000u, 0x41b40000u, 0x41b60000u,
        0x42bfffffu, 0x42c00000u, 0x42c00001u, 0x42c08000u, 0x42c10000u, 0x42c10000u, 0x42c10000u, 0x42c18000u,
        0x42c7ffffu, 0x42c80000u, 0x42c80001u, 0x42c88000u, 0x42c90000u, 0x42c90000u, 0x42c90000u, 0x42c98000u,
        0x42ffffffu, 0x43000000u, 0x43000001u, 0x43004000u, 0x43008000u, 0x43008000u, 0x43008000u, 0x4300c000u,
        0x437effffu, 0x437f0000u, 0x437f0001u, 0x437f4000u, 0x437f8000u, 0x437f8000u, 0x437f8000u, 0x437fc000u,
        0x437fffffu, 0x43800000u, 0x43800001u, 0x43802000u, 0x43804000u, 0x43804000u, 0x43804000u, 0x43806000u,
        0x43807fffu, 0x43808000u, 0x43808001u, 0x4380a000u, 0x4380c000u, 0x4380c000u, 0x4380c000u, 0x4380e000u,
};
static const Asked BAD[] = {
        {0x41400000u, 0x00000000u, 0u}, {0x43960000u, 0x00000000u, 0u}, {0x00000000u, 0x00000000u, 0u}, {0x41400000u, 0xbf800000u, 0u},
        {0x43960000u, 0xbf800000u, 0u}, {0xbf800000u, 0xbf800000u, 0u}, {0x41400000u, 0x7fc00000u, 0u}, {0x43960000u, 0x7fc00000u, 0u},
        {0x7fc00000u, 0x7fc00000u, 0u}, {0x41400000u, 0x7f800000u, 0u}, {0x43960000u, 0x7f800000u, 0u}, {0x7f800000u, 0x7f800000u, 0u},
        {0x41400000u, 0x3f800000u, 4u}, {0x43960000u, 0x3f800000u, 4u}, {0x41400000u, 0x3f800000u, 4294967295u},
};

void entry(void) {
    void *family = NULL;
    void *font = NULL;
    void *system;
    DWORD index = 0, i, k;
    BOOL exists = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwmode");
    SLOT(collection, 5, FINDFN)(collection, GOTHIC, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 5, ATFN)(family, 0, &font);
    SLOT(font, 13, OUTFN)(font, &face);
    SLOT(factory, 10, OUTFN)(factory, &params);
    for (i = 0; i < COUNT(SIZES); i++) {
        mode("em", SIZES[i].em, SIZES[i].ratio, SIZES[i].measuring);
    }
    for (i = 0; i < COUNT(NEAR); i++) {
        mode("near", NEAR[i], F_ONE, 0);
    }
    system = params;
    for (k = 0; k <= 6; k++) {
        add_field("param ", k);
        flush();
        params = NULL;
        SLOT(factory, 12, CUSTOMFN)(factory, F_ONE, 0, 0, 0, k, &params);
        for (i = 0; i <= 3; i++) {
            mode(" ", 0x41400000u, F_ONE, i);
            mode(" ", 0x43960000u, F_ONE, i);
        }
        release(params);
    }
    params = system;
    for (i = 0; i < COUNT(BAD); i++) {
        mode("bad", BAD[i].em, BAD[i].ratio, BAD[i].measuring);
    }
    params = NULL;
    mode("null params", 0x41400000u, F_ONE, 0);
    params = system;
    guarded("null mode", null_mode);
    put("dwmode: done\r\n");
    ExitProcess(42);
}
