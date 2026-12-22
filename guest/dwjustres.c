/*
 * DirectWrite の文字のレイアウトの両端揃え (JUSTIFIED) で、余りを配り終えた後の端数の行き先。書体は MS ゴシック。
 *
 * - <文字列> <幅>: 一行目の送り幅とずらし。幅を 1/8 と 1/7 ずつ広げる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

static HRESULT WINAPI kept_run(void *self, void *context, DWORD x, DWORD y, DWORD measuring, const GlyphRun *run, const RunDescription *about, void *effect) {
    DWORD i;
    (void)self;
    (void)context;
    (void)x;
    (void)measuring;
    (void)about;
    (void)effect;
    if (*(float *)&y > 20.0f) {
        return 0;
    }
    for (i = 0; i < run->count; i++) {
        add(" ");
        add_hex(run->advances[i], 8);
        add("/");
        add_hex(run->offsets == NULL ? 0 : run->offsets[2 * i], 8);
    }
    return 0;
}
static HRESULT WINAPI kept_ref(void *self) {
    (void)self;
    return 1;
}
static HRESULT WINAPI kept_snapping(void *self, void *context, BOOL *disabled) {
    (void)self;
    (void)context;
    *disabled = 1;
    return 0;
}
static HRESULT WINAPI kept_transform(void *self, void *context, DWORD *matrix) {
    DWORD i;
    (void)self;
    (void)context;
    for (i = 0; i < 6; i++) {
        matrix[i] = i == 0 || i == 3 ? F_ONE : 0;
    }
    return 0;
}
static HRESULT WINAPI kept_pixels(void *self, void *context, DWORD *pixels) {
    (void)self;
    (void)context;
    *pixels = F_ONE;
    return 0;
}
static const void *const KEPT[] = {(const void *)on_query, (const void *)kept_ref, (const void *)kept_ref, (const void *)kept_snapping, (const void *)kept_transform, (const void *)kept_pixels, (const void *)kept_run, (const void *)on_underline, (const void *)on_strike, (const void *)on_inline};
static const void *const *keeper = KEPT;

static const WCHAR R_KANA[] = {0x3042, 0x3044, 0x3001, 0x3046, 0x3048, 0x3002, 0x304A, ' ', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a'};
static const WCHAR R_BOTH[] = {0x3042, ' ', 'b', 'c', 0x3000, 'd', 0x6F22, '-', 0x3044, ' ', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a'};
static const WCHAR R_WORD[] = {'b', 'c', ' ', 'd', 'e', 'f', ' ', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a'};
static const WCHAR R_WIDE[] = {0x3042, 0x3000, 'b', ' ', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a', 'a'};
static const struct {
    Sample sample;
    float width;
} ROWS[] = {{SAMPLE("kana", R_KANA), 112.0f}, {SAMPLE("both", R_BOTH), 104.0f}, {SAMPLE("word", R_WORD), 48.0f}, {SAMPLE("wide", R_WIDE), 40.0f}};

static void swept(const Sample *sample, float width, DWORD size, float scale) {
    static const float STEPS[] = {0.125f, 1.0f / 7.0f};
    DWORD i, k;
    for (i = 0; i < COUNT(STEPS); i++) {
        void *layout = laid(sample, 0x42c80000u, size);
        SLOT(layout, 3, SETFN)(layout, 3);
        for (k = 1; k <= 160; k++) {
            float side = width * scale + (float)k * STEPS[i];
            SLOT(layout, 28, SETFN)(layout, *(DWORD *)&side);
            add(sample->name);
            add(" ");
            add_hex(size, 8);
            add(" ");
            add_hex(*(DWORD *)&side, 8);
            SLOT(layout, 58, DRAWFN)(layout, NULL, (void *)&keeper, 0, 0);
            flush();
        }
        release(layout);
    }
}
void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwjustres");
    for (i = 0; i < COUNT(ROWS); i++) {
        swept(&ROWS[i].sample, ROWS[i].width, 0x41800000u, 1.0f);
        swept(&ROWS[i].sample, ROWS[i].width, 0x41500000u, 0.8125f);
    }
    put("dwjustres: done\r\n");
    ExitProcess(42);
}
