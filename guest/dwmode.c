/*
 * IDWriteFontFace::GetRecommendedRenderingMode の規則。MS Gothic の普通の書体で確かめる。
 *
 * - em: 大きさを 1 ずつ増やして、答えが変わる所。1 DIP の画素の数も変える。
 * - near: 変わる所の前後の小数。
 * - param: 描画の設定の方法 (0 から 6) が既定でないとき。
 * - bad: 測り方の範囲の外、1 DIP の画素の数の誤り、NULL の設定と出力先。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *MODEFN)(void *self, DWORD em, DWORD ppd, DWORD measuring, void *params, DWORD *mode);
typedef HRESULT(WINAPI *CUSTOM)(void *self, DWORD gamma, DWORD contrast, DWORD level, DWORD geometry, DWORD mode, void **got);

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static void *face;
static void *params;

static DWORD bits_of(int whole) { return float_bits((float)whole); }
static void ask(const char *name, DWORD em, DWORD ppd, DWORD measuring, void *with) {
    DWORD mode = MARK;
    HRESULT hr = SLOT(face, 15, MODEFN)(face, em, ppd, measuring, with, &mode);
    add(name);
    add(" ");
    add_hex(em, 8);
    add(" ");
    add_hex(ppd, 8);
    add_field(" ", measuring);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" mode=", mode);
    flush();
}
static void sweep(DWORD ppd) {
    DWORD measuring;
    for (measuring = 0; measuring < 3; measuring++) {
        DWORD last = MARK;
        int em;
        for (em = 1; em <= 600; em++) {
            DWORD mode = MARK;
            SLOT(face, 15, MODEFN)(face, bits_of(em), ppd, measuring, params, &mode);
            if (mode != last) {
                ask("em", bits_of(em), ppd, measuring, params);
                last = mode;
            }
        }
    }
}
static void null_params(void) { ask("null params", bits_of(12), F_ONE, 0, NULL); }
static void null_mode(void) { result("null mode", SLOT(face, 15, MODEFN)(face, bits_of(12), F_ONE, 0, params, NULL)); }

void entry(void) {
    static const DWORD PPDS[] = {F_ONE, 0x3fc00000u, 0x40000000u, 0x3f000000u, 0x3fa00000u};
    static const DWORD WRONG[] = {0u, F_NEG_ONE, F_NAN, F_INF};
    static const int EDGES[] = {8, 9, 10, 20, 21, 22, 96, 100, 128, 255, 256, 257};
    void *family = NULL;
    void *font = NULL;
    DWORD index = 0, i, k;
    BOOL exists = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwmode");
    SLOT(collection, 5, FINDFN)(collection, GOTHIC, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 5, ATFN)(family, 0, &font);
    SLOT(font, 13, OUTFN)(font, &face);
    SLOT(factory, 10, OUTFN)(factory, &params);
    for (i = 0; i < COUNT(PPDS); i++) {
        sweep(PPDS[i]);
    }
    for (i = 0; i < COUNT(EDGES); i++) {
        static const DWORD PARTS[] = {0xffffffffu, 0u, 1u, 0x3e800000u, 0x3efffff0u, 0x3f000000u, 0x3f000010u, 0x3f400000u};
        for (k = 0; k < COUNT(PARTS); k++) {
            DWORD em = bits_of(EDGES[i]);
            if (PARTS[k] == 0xffffffffu || PARTS[k] <= 1u) {
                em += PARTS[k];
            } else {
                union {
                    DWORD bits;
                    float value;
                } part;
                part.bits = PARTS[k];
                em = float_bits((float)EDGES[i] + part.value);
            }
            ask("near", em, F_ONE, 0, params);
        }
    }
    for (i = 0; i <= 6; i++) {
        void *custom = NULL;
        SLOT(factory, 12, CUSTOM)(factory, F_ONE, F_ONE, F_ONE, 0, i, &custom);
        add_field("param ", i);
        flush();
        for (k = 0; k <= 3; k++) {
            ask(" ", bits_of(12), F_ONE, k, custom);
            ask(" ", bits_of(300), F_ONE, k, custom);
        }
        release(custom);
    }
    for (i = 0; i < COUNT(WRONG); i++) {
        ask("bad", bits_of(12), WRONG[i], 0, params);
        ask("bad", bits_of(300), WRONG[i], 0, params);
        ask("bad", WRONG[i], WRONG[i], 0, params);
    }
    ask("bad", bits_of(12), F_ONE, 4, params);
    ask("bad", bits_of(300), F_ONE, 4, params);
    ask("bad", bits_of(12), F_ONE, 0xffffffffu, params);
    guarded("null params", null_params);
    at = 0;
    guarded("null mode", null_mode);
    release(params);
    release(face);
    release(font);
    release(family);
    put("dwmode: done\r\n");
    ExitProcess(42);
}
