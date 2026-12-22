/*
 * DirectWrite の文字のレイアウトの描画 (IDWriteTextLayout::Draw) が、描き手 (IDWriteTextRenderer) を呼ぶ順と引数。
 *
 * - run: DrawGlyphRun の位置・測り方・字の並び・送り幅・ずらし・向きと、説明 (地域・文字列・字との対応・文字列の中の位置)。
 * - under・strike: 下線と取り消し線の位置と、寸法の語。
 * - snap・transform・ppd: 画素に揃えるかの問い合わせ。答えを変えた描画では、位置の揃え方が変わる。
 * - fail: 呼び出しのそれぞれが失敗を返したときの Draw の答えと、続きの呼び出し。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *RANGEDFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SPACEDFN)(void *self, DWORD leading, DWORD trailing, DWORD least, DWORD start, DWORD length);
typedef HRESULT(WINAPI *NAMEDFN)(void *self, const WCHAR *name, DWORD start, DWORD length);
typedef HRESULT(WINAPI *EFFECTFN)(void *self, void *effect, DWORD start, DWORD length);
typedef HRESULT(WINAPI *DRAWFN)(void *self, void *context, void *renderer, DWORD x, DWORD y);

/* DWRITE_GLYPH_RUN と DWRITE_GLYPH_RUN_DESCRIPTION。 */
typedef struct {
    void *face;
    DWORD em;
    DWORD count;
    const unsigned short *glyphs;
    const DWORD *advances;
    const DWORD *offsets;
    BOOL sideways;
    DWORD level;
} GlyphRun;
typedef struct {
    const WCHAR *locale;
    const WCHAR *string;
    DWORD length;
    const unsigned short *clusters;
    DWORD position;
} RunDescription;

/* 描き手の答え。`failing` 番目の呼び出しは `failure` を返す。 */
static BOOL snapping_disabled;
static DWORD pixels_per_dip = F_ONE;
static DWORD transform[6] = {F_ONE, 0, 0, F_ONE, 0, 0};
static DWORD calls, failing;
static const HRESULT FAILURE = (HRESULT)0x80001234u;
static void *drawn_layout;

static HRESULT replied(void) {
    calls++;
    flush();
    return calls == failing ? FAILURE : 0;
}
static HRESULT WINAPI on_query(void *self, const GUID *iid, void **got) {
    (void)self;
    add("  query ");
    add_hex(iid->a, 8);
    *got = NULL;
    flush();
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI on_add_ref(void *self) {
    (void)self;
    add("  add ref");
    flush();
    return 2;
}
static DWORD WINAPI on_release(void *self) {
    (void)self;
    add("  release");
    flush();
    return 1;
}
static HRESULT WINAPI on_snapping(void *self, void *context, BOOL *disabled) {
    (void)self;
    add_field("  snap context=", (DWORD)context);
    *disabled = snapping_disabled;
    return replied();
}
static HRESULT WINAPI on_transform(void *self, void *context, DWORD *matrix) {
    DWORD i;
    (void)self;
    add_field("  transform context=", (DWORD)context);
    for (i = 0; i < 6; i++) {
        matrix[i] = transform[i];
    }
    return replied();
}
static HRESULT WINAPI on_pixels(void *self, void *context, DWORD *pixels) {
    (void)self;
    add_field("  ppd context=", (DWORD)context);
    *pixels = pixels_per_dip;
    return replied();
}
static HRESULT WINAPI on_run(void *self, void *context, DWORD x, DWORD y, DWORD measuring, const GlyphRun *run, const RunDescription *about, void *effect) {
    DWORD i;
    (void)self;
    add_field("  run context=", (DWORD)context);
    add(" at=");
    add_hex(x, 8);
    add(",");
    add_hex(y, 8);
    add_field(" measuring=", measuring);
    add(" em=");
    add_hex(run->em, 8);
    add_field(" sideways=", (DWORD)run->sideways);
    add_field(" level=", run->level);
    add_field(" effect=", (DWORD)effect);
    add_field(" sim=", SLOT(run->face, 6, GETFN)(run->face));
    add_field(" count=", run->count);
    for (i = 0; i < run->count; i++) {
        add_field(i == 0 ? " " : ",", run->glyphs[i]);
        add("/");
        add_hex(run->advances[i], 8);
        if (run->offsets != NULL && (run->offsets[2 * i] != 0 || run->offsets[2 * i + 1] != 0)) {
            add("/");
            add_words(&run->offsets[2 * i], 2);
        }
    }
    add_field(" offsets=", run->offsets != NULL);
    add_field(" position=", about->position);
    add_field(" length=", about->length);
    add(" locale=\"");
    add_wide(about->locale);
    add("\" clusters=");
    for (i = 0; i < about->length; i++) {
        add_field(i == 0 ? "" : ",", about->clusters[i]);
    }
    add(" text=");
    for (i = 0; i < about->length; i++) {
        add(i == 0 ? "" : ",");
        add_hex(about->string[i], 4);
    }
    return replied();
}
/* 線の寸法: 幅・太さ・ずらし・(下線なら) 字の高さ・読む向き・流れる向き・地域・測り方。 */
static HRESULT lined(const char *name, void *context, DWORD x, DWORD y, const DWORD *words, DWORD numbers, void *effect) {
    add("  ");
    add(name);
    add_field(" context=", (DWORD)context);
    add(" at=");
    add_hex(x, 8);
    add(",");
    add_hex(y, 8);
    add(" ");
    add_words(words, numbers + 2);
    add(" locale=\"");
    if (words[numbers + 2] > 0xFFFFu) {
        add_wide((const WCHAR *)words[numbers + 2]);
    } else {
        add_hex(words[numbers + 2], 8);
    }
    add_field("\" measuring=", words[numbers + 3]);
    add_field(" effect=", (DWORD)effect);
    return replied();
}
static HRESULT WINAPI on_underline(void *self, void *context, DWORD x, DWORD y, const DWORD *words, void *effect) {
    (void)self;
    return lined("under", context, x, y, words, 4, effect);
}
static HRESULT WINAPI on_strike(void *self, void *context, DWORD x, DWORD y, const DWORD *words, void *effect) {
    (void)self;
    return lined("strike", context, x, y, words, 3, effect);
}
static HRESULT WINAPI on_inline(void *self, void *context, DWORD x, DWORD y, void *object, BOOL sideways, BOOL right_to_left, void *effect) {
    (void)self;
    (void)object;
    (void)effect;
    add_field("  inline context=", (DWORD)context);
    add(" at=");
    add_hex(x, 8);
    add(",");
    add_hex(y, 8);
    add_field(" sideways=", (DWORD)sideways);
    add_field(" rtl=", (DWORD)right_to_left);
    return replied();
}
static const void *const METHODS[] = {(const void *)on_query, (const void *)on_add_ref, (const void *)on_release, (const void *)on_snapping, (const void *)on_transform, (const void *)on_pixels, (const void *)on_run, (const void *)on_underline, (const void *)on_strike, (const void *)on_inline};
static const void *const *renderer = METHODS;

static void *laid(const Sample *sample, DWORD width, DWORD size) {
    void *format = gothic(size);
    void *got = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, sample->units, sample->length, format, width, 0x42c80000u, &got);
    release(format);
    return got;
}
static void draw(const char *name, void *layout, DWORD x, DWORD y) {
    HRESULT hr;
    calls = 0;
    add("draw ");
    add(name);
    flush();
    SetLastError(MARK);
    hr = SLOT(layout, 58, DRAWFN)(layout, (void *)7, (void *)&renderer, x, y);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" error=", GetLastError());
    add_field(" calls=", calls);
    flush();
}
static void null_renderer(void) { result("null renderer", SLOT(drawn_layout, 58, DRAWFN)(drawn_layout, NULL, NULL, 0, 0)); }

/* 位置の揃え方: 倍率と、変換の行列 (拡大・ずらし・90 度・斜め) と、揃えない描き手。 */
static void snapped(void) {
    static const DWORD SCALES[] = {F_ONE, 0x3fa00000u, 0x40000000u, 0, F_NEG_ONE, F_NAN};
    static const DWORD MATRICES[][6] = {
        {F_ONE, 0, 0, F_ONE, 0x3e800000u, 0x3e99999au},
        {0x40000000u, 0, 0, 0x40000000u, 0, 0},
        {0, F_ONE, F_NEG_ONE, 0, 0, 0x3e99999au},
        {F_ONE, 0x3f000000u, 0, F_ONE, 0, 0},
        {F_ONE, 0, 0, 0, 0, 0},
        {F_ONE, 0, 0, F_NEG_ONE, 0, 0x3e99999au},
    };
    static const DWORD PLAIN[6] = {F_ONE, 0, 0, F_ONE, 0, 0};
    DWORD i, k;
    void *layout = laid(&SAMPLES[2], 0x42480000u, 0x41480000u);
    for (i = 0; i < 2; i++) {
        snapping_disabled = (BOOL)i;
        draw(i == 0 ? "snapped" : "loose", layout, 0x3e99999au, 0x3f333333u);
    }
    snapping_disabled = 0;
    for (i = 0; i < COUNT(SCALES); i++) {
        pixels_per_dip = SCALES[i];
        draw("scaled", layout, 0x3e99999au, 0x3f333333u);
    }
    pixels_per_dip = F_ONE;
    for (i = 0; i < COUNT(MATRICES); i++) {
        for (k = 0; k < 6; k++) {
            transform[k] = MATRICES[i][k];
        }
        draw("moved", layout, 0x3e99999au, 0x3f333333u);
    }
    for (k = 0; k < 6; k++) {
        transform[k] = PLAIN[k];
    }
    for (i = 1; i <= 7; i++) {
        failing = i;
        draw("fail", layout, 0, 0);
    }
    failing = 0;
    drawn_layout = layout;
    guarded("null renderer", null_renderer);
    release(layout);
}
/* 範囲ごとの書式で、字の並びが分かれるところ。 */
static void ranged(void) {
    static const WCHAR JAPANESE[] = {'j', 'a', '-', 'j', 'p', 0};
    void *layout = laid(&SAMPLES[2], 0x447a0000u, 0x41800000u);
    SLOT(layout, 36, RANGEDFN)(layout, 1, 1, 7);
    draw("underlined", layout, 0, 0);
    SLOT(layout, 37, RANGEDFN)(layout, 1, 3, 9);
    draw("struck", layout, 0, 0);
    SLOT(layout, 35, RANGEDFN)(layout, 0x41c00000u, 6, 5);
    draw("larger", layout, 0, 0);
    SLOT(layout, 32, RANGEDFN)(layout, 700, 2, 2);
    draw("bolder", layout, 0, 0);
    SLOT(layout, 41, NAMEDFN)(layout, JAPANESE, 0, 1);
    draw("locale", layout, 0, 0);
    SLOT(layout, 69, SPACEDFN)(layout, F_ONE, 0x40000000u, 0x41200000u, 9, 3);
    draw("spaced", layout, 0, 0);
    metrics_and_lines("ranged", layout);
    clusters("ranged", layout);
    release(layout);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwdraw");
    for (i = 0; i < COUNT(SAMPLES); i++) {
        void *layout = laid(&SAMPLES[i], 0x42480000u, 0x41800000u);
        draw(SAMPLES[i].name, layout, 0, 0);
        release(layout);
    }
    ranged();
    snapped();
    put("dwdraw: done\r\n");
    ExitProcess(42);
}
