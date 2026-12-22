/*
 * DirectWrite の文字のレイアウトの、揃え方・読む向き・切り詰め・書体の混ざった行の描画 (IDWriteTextLayout::Draw)。
 *
 * - aligned: 揃え方と、段落の揃え方と、読む向きごとの描画と寸法。
 * - trimmed: 切り詰めの単位と印の有無ごとの描画と、行の寸法の最後の語。
 * - fonts: 書体と大きさの混ざった行。
 * - effect: 描く効果の範囲と、置き換えた物 (IDWriteInlineObject) の呼ばれ方。
 * - gdi: GDI に合わせたレイアウトの描画。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

typedef HRESULT(WINAPI *TRIMFN)(void *self, const DWORD *trimming, void *sign);
typedef HRESULT(WINAPI *SIGNFN)(void *self, void *format, void **sign);
typedef HRESULT(WINAPI *OBJECTFN)(void *self, void *object, DWORD start, DWORD length);

static HRESULT WINAPI object_draw(void *self, void *context, void *painter, DWORD x, DWORD y, BOOL sideways, BOOL right_to_left, void *effect) {
    (void)self;
    add_field("  object context=", (DWORD)context);
    add_field(" painter=", painter == (void *)&renderer);
    add(" at=");
    add_hex(x, 8);
    add(",");
    add_hex(y, 8);
    add_field(" sideways=", (DWORD)sideways);
    add_field(" rtl=", (DWORD)right_to_left);
    add_field(" effect=", (DWORD)effect);
    flush();
    return 0;
}
/* 幅 20、高さ 24、基線 18。 */
static HRESULT WINAPI object_metrics(void *self, DWORD *metrics) {
    (void)self;
    metrics[0] = 0x41a00000u;
    metrics[1] = 0x41c00000u;
    metrics[2] = 0x41900000u;
    metrics[3] = 0;
    return 0;
}
static HRESULT WINAPI object_overhang(void *self, DWORD *overhang) {
    DWORD i;
    (void)self;
    for (i = 0; i < 4; i++) {
        overhang[i] = 0;
    }
    return 0;
}
static DWORD break_before, break_after;
static HRESULT WINAPI object_breaks(void *self, DWORD *before, DWORD *after) {
    (void)self;
    *before = break_before;
    *after = break_after;
    return 0;
}
static HRESULT WINAPI object_query(void *self, const GUID *iid, void **got) {
    (void)self;
    (void)iid;
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI object_count(void *self) {
    (void)self;
    return 1;
}
static const void *const OBJECT_METHODS[] = {(const void *)object_query, (const void *)object_count, (const void *)object_count, (const void *)object_draw, (const void *)object_metrics, (const void *)object_overhang, (const void *)object_breaks};
static const void *const *object = OBJECT_METHODS;

static void whole(const char *name, void *layout) {
    draw(name, layout, 0, 0);
    metrics_and_lines(name, layout);
}
static void aligned(void) {
    DWORD i, k;
    for (i = 0; i < 3; i++) {
        const Sample *sample = &SAMPLES[i == 0 ? 2 : i == 1 ? 4 : 10];
        for (k = 0; k < 4 * 2; k++) {
            void *layout = laid(sample, 0x42500000u, 0x41800000u);
            SLOT(layout, 3, SETFN)(layout, k % 4);
            SLOT(layout, 6, SETFN)(layout, k / 4);
            SLOT(layout, 4, SETFN)(layout, k % 3);
            add_field("aligned ", k);
            add(" ");
            whole(sample->name, layout);
            release(layout);
        }
    }
    for (k = 0; k < 4 * 2; k++) {
        void *layout = laid(&SAMPLES[2], 0x42500000u, 0x41800000u);
        SLOT(layout, 3, SETFN)(layout, k % 4);
        SLOT(layout, 6, SETFN)(layout, k / 4);
        SLOT(layout, 5, SETFN)(layout, 1);
        add_field("overflow ", k);
        add(" ");
        whole("words", layout);
        release(layout);
    }
}
static void trimmed(void) {
    static const DWORD TRIMMINGS[][3] = {{0, 0, 0}, {1, 0, 0}, {2, 0, 0}, {1, 'w', 1}, {2, ' ', 1}, {1, 'l', 2}};
    static const DWORD SIDES[] = {0x42500000u, 0x41c00000u, 0x40000000u};
    DWORD i, k;
    void *format = gothic(0x41800000u), *sign = NULL;
    result("sign", SLOT(factory, 20, SIGNFN)(factory, format, &sign));
    for (i = 0; i < COUNT(TRIMMINGS) * 2; i++) {
        for (k = 0; k < COUNT(SIDES); k++) {
            void *layout = laid(&SAMPLES[2], SIDES[k], 0x41800000u);
            SLOT(layout, 5, SETFN)(layout, 1);
            add_field("trimmed ", i / 2);
            add_field(" ", i % 2);
            add_field(" ", k);
            add(" set=");
            add_hex((DWORD)SLOT(layout, 9, TRIMFN)(layout, TRIMMINGS[i / 2], i % 2 == 0 ? NULL : sign), 8);
            add(" ");
            whole("words", layout);
            clusters(" words", layout);
            release(layout);
        }
    }
    for (k = 0; k < 2; k++) {
        void *layout = laid(&SAMPLES[2], 0x42200000u, 0x41800000u);
        SLOT(layout, 29, SETFN)(layout, 0x41a00000u);
        SLOT(layout, 9, TRIMFN)(layout, TRIMMINGS[1], sign);
        SLOT(layout, 5, SETFN)(layout, k * 2);
        add_field("trimmed low ", k);
        add(" ");
        whole("words", layout);
        release(layout);
    }
    release(sign);
    release(format);
}
static void fonts(void) {
    static const WCHAR PROPORTIONAL[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
    static const WCHAR UI[] = {'M', 'S', ' ', 'U', 'I', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
    static const WCHAR ABSENT[] = {'N', 'o', ' ', 'S', 'u', 'c', 'h', 0};
    static const WCHAR *const NAMES[] = {PROPORTIONAL, UI, ABSENT};
    DWORD i;
    for (i = 0; i < COUNT(NAMES); i++) {
        void *layout = laid(&SAMPLES[10], 0x42c80000u, 0x41880000u);
        SLOT(layout, 31, NAMEDFN)(layout, NAMES[i], 2, 6);
        SLOT(layout, 35, RANGEDFN)(layout, 0x41100000u, 9, 1);
        add_field("fonts ", i);
        add(" ");
        whole("mixed", layout);
        clusters(" mixed", layout);
        SLOT(layout, 33, RANGEDFN)(layout, 2, 0, 5);
        SLOT(layout, 34, RANGEDFN)(layout, 7, 4, 3);
        add(" slanted ");
        whole("mixed", layout);
        release(layout);
    }
}
static void effects(void) {
    DWORD i;
    void *layout = laid(&SAMPLES[2], 0x42c80000u, 0x41800000u);
    result("effect", SLOT(layout, 38, OBJECTFN)(layout, (void *)&object, 2, 5));
    whole("effect", layout);
    SLOT(layout, 36, RANGEDFN)(layout, 1, 0, 15);
    whole("effect under", layout);
    result("effect gone", SLOT(layout, 38, OBJECTFN)(layout, NULL, 0, 15));
    release(layout);
    for (i = 0; i < 4; i++) {
        break_before = i;
        break_after = 3 - i;
        layout = laid(&SAMPLES[2], 0x42c80000u, 0x41800000u);
        add_field("object ", i);
        add(" ");
        result("set", SLOT(layout, 39, OBJECTFN)(layout, (void *)&object, 3, 2));
        whole("words", layout);
        clusters(" words", layout);
        release(layout);
    }
}
static void compatible(void) {
    static const DWORD SIZES[] = {0x41500000u, 0x4139999au};
    static const DWORD SCALES[] = {F_ONE, 0x3fa00000u};
    DWORD i;
    for (i = 0; i < 8; i++) {
        void *format = gothic(SIZES[i / 4]), *layout = NULL;
        SLOT(factory, 19, GDILAYOUTFN)(factory, SAMPLES[10].units, SAMPLES[10].length, format, 0x42480000u, 0x42c80000u, SCALES[i / 2 % 2], NULL, (BOOL)(i % 2), &layout);
        add_field("gdi ", i);
        add(" ");
        whole("mixed", layout);
        clusters(" mixed", layout);
        release(layout);
        release(format);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwdrawn");
    aligned();
    trimmed();
    fonts();
    effects();
    compatible();
    put("dwdrawn: done\r\n");
    ExitProcess(42);
}
