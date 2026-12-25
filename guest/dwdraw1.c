/*
 * DirectWrite の描き手が IDWriteTextRenderer1 に応じるときの IDWriteTextLayout::Draw の呼び出し。
 *
 * 照会に応じた描き手の、向き (DWRITE_GLYPH_ORIENTATION_ANGLE) を持つ方法の引数と、AddRef・Release の順と、照会の失敗の仕方。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

static HRESULT reply_code;
static BOOL give;
static const void *const *newer;

static HRESULT WINAPI ready_query(void *self, const GUID *iid, void **got) {
    (void)self;
    add("  query ");
    add_hex(iid->a, 8);
    flush();
    *got = give ? (void *)&newer : NULL;
    return reply_code;
}
static DWORD WINAPI newer_add_ref(void *self) {
    (void)self;
    add("  newer add ref");
    flush();
    return 2;
}
static DWORD WINAPI newer_release(void *self) {
    (void)self;
    add("  newer release");
    flush();
    return 1;
}
static HRESULT WINAPI newer_snapping(void *self, void *context, BOOL *disabled) {
    add("  newer");
    return on_snapping(self, context, disabled);
}
static HRESULT WINAPI newer_transform(void *self, void *context, DWORD *matrix) {
    add("  newer");
    return on_transform(self, context, matrix);
}
static HRESULT WINAPI newer_pixels(void *self, void *context, DWORD *pixels) {
    add("  newer");
    return on_pixels(self, context, pixels);
}
static HRESULT WINAPI turned_run(void *self, void *context, DWORD x, DWORD y, DWORD angle, DWORD measuring, const GlyphRun *run, const RunDescription *about, void *effect) {
    add_field("  angle=", angle);
    return on_run(self, context, x, y, measuring, run, about, effect);
}
static HRESULT WINAPI turned_under(void *self, void *context, DWORD x, DWORD y, DWORD angle, const DWORD *words, void *effect) {
    add_field("  angle=", angle);
    return on_underline(self, context, x, y, words, effect);
}
static HRESULT WINAPI turned_strike(void *self, void *context, DWORD x, DWORD y, DWORD angle, const DWORD *words, void *effect) {
    add_field("  angle=", angle);
    return on_strike(self, context, x, y, words, effect);
}
static HRESULT WINAPI turned_inline(void *self, void *context, DWORD x, DWORD y, DWORD angle, void *object, BOOL sideways, BOOL right_to_left, void *effect) {
    add_field("  angle=", angle);
    return on_inline(self, context, x, y, object, sideways, right_to_left, effect);
}
static const void *const NEWER[] = {(const void *)ready_query, (const void *)newer_add_ref, (const void *)newer_release, (const void *)newer_snapping, (const void *)newer_transform, (const void *)newer_pixels, (const void *)on_run, (const void *)on_underline, (const void *)on_strike, (const void *)on_inline, (const void *)turned_run, (const void *)turned_under, (const void *)turned_strike, (const void *)turned_inline};
static const void *const OLDER[] = {(const void *)ready_query, (const void *)on_add_ref, (const void *)on_release, (const void *)on_snapping, (const void *)on_transform, (const void *)on_pixels, (const void *)on_run, (const void *)on_underline, (const void *)on_strike, (const void *)on_inline};

void entry(void) {
    void *layout;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwdraw1");
    renderer = OLDER;
    newer = NEWER;
    layout = laid(&SAMPLES[2], 0x42480000u, 0x41800000u);
    SLOT(layout, 36, RANGEDFN)(layout, 1, 1, 7);
    SLOT(layout, 37, RANGEDFN)(layout, 1, 3, 9);
    give = 1;
    draw("newer", layout, 0x3e99999au, 0x3f333333u);
    failing = 1;
    draw("newer fail", layout, 0, 0);
    failing = 4;
    draw("newer fail", layout, 0, 0);
    failing = 0;
    reply_code = 1;
    draw("false", layout, 0, 0);
    reply_code = (HRESULT)0x80004005u;
    draw("failed with pointer", layout, 0, 0);
    give = 0;
    draw("failed", layout, 0, 0);
    release(layout);
    for (i = 0; i < 2; i++) {
        give = i == 0;
        reply_code = give ? 0 : (HRESULT)0x80004002u;
        layout = laid(&SAMPLES[0], 0x42480000u, 0x41800000u);
        draw("empty", layout, 0, 0);
        release(layout);
    }
    put("dwdraw1: done\r\n");
    ExitProcess(42);
}
