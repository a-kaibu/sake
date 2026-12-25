/*
 * DirectWrite のレイアウトの、行の中のオブジェクト (IDWriteInlineObject) と、切り詰めの印と、切り詰めた行の描画。
 *
 * - 呼ばれる方法の順と引数、範囲の位置と大きさによる行と字の寸法。
 * - 折り返せる条件 (DWRITE_BREAK_CONDITION) と、方法の失敗。
 * - 切り詰めの印を据えた行と、印の無い切り詰めの行の描画。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

IMPORT void *WINAPI VirtualAlloc(void *address, DWORD size, DWORD type, DWORD protect);

typedef HRESULT(WINAPI *WRAPFN)(void *self, DWORD wrapping);
typedef HRESULT(WINAPI *TRIMFN)(void *self, const DWORD *trimming, void *sign);
typedef HRESULT(WINAPI *INLINEFN)(void *self, void *object, DWORD start, DWORD length);

/* 据えるオブジェクトの答え。 */
typedef struct {
    const void *const *methods;
    DWORD number, width, height, baseline, sideways, before, after, failing, references;
} Object;

static const WCHAR SPACE_WORDS[] = {'a', 'b', ' ', 'c', 'd', ' ', 'e', 'f', ' ', 'g', 'h'};

static void said(const Object *object, const char *what) {
    add_field("  object ", object->number);
    add(" ");
    add(what);
}
static HRESULT WINAPI object_query(Object *self, const GUID *iid, void **got) {
    said(self, "query ");
    add_hex(iid->a, 8);
    flush();
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI object_add_ref(Object *self) {
    return ++self->references;
}
static DWORD WINAPI object_release(Object *self) {
    return --self->references;
}
static HRESULT WINAPI object_draw(Object *self, void *context, void *renderer_, DWORD x, DWORD y, BOOL sideways, BOOL right_to_left, void *effect) {
    said(self, "draw");
    add_field(" context=", (DWORD)context);
    add_field(" renderer=", renderer_ == (void *)&renderer);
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
static HRESULT WINAPI object_metrics(Object *self, DWORD *metrics) {
    said(self, "metrics");
    flush();
    metrics[0] = self->width;
    metrics[1] = self->height;
    metrics[2] = self->baseline;
    metrics[3] = self->sideways;
    return self->failing == 1 ? FAILURE : 0;
}
static HRESULT WINAPI object_overhang(Object *self, DWORD *overhang) {
    said(self, "overhang");
    flush();
    overhang[0] = overhang[1] = overhang[2] = overhang[3] = 0;
    return self->failing == 2 ? FAILURE : 0;
}
static HRESULT WINAPI object_breaks(Object *self, DWORD *before, DWORD *after) {
    said(self, "breaks");
    flush();
    *before = self->before;
    *after = self->after;
    return self->failing == 3 ? FAILURE : 0;
}
static const void *const OBJECT[] = {(const void *)object_query, (const void *)object_add_ref, (const void *)object_release, (const void *)object_draw, (const void *)object_metrics, (const void *)object_overhang, (const void *)object_breaks};

static Object object_of(DWORD number, DWORD width, DWORD height, DWORD baseline) {
    Object object = {OBJECT, number, width, height, baseline, 0, 0, 0, 0, 1};
    return object;
}
/* 持たれている参照の数を書く。呼び出しの順は約束ではないので、API の呼び出しの後の数だけを比べる。 */
static void counted(const Object *object) {
    add_field("  object ", object->number);
    add_field(" references ", object->references);
    flush();
}
/* 寸法と行と字のまとまりを書き、描く。 */
static void shown(const char *name, void *layout) {
    metrics_and_lines(name, layout);
    clusters(name, layout);
    draw(name, layout, 0, 0);
}
static void *words(DWORD width) {
    void *format = gothic(0x41800000u);
    void *got = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, SPACE_WORDS, COUNT(SPACE_WORDS), format, width, 0x43480000u, &got);
    release(format);
    return got;
}
static HRESULT set_object(void *layout, Object *object, DWORD start, DWORD length) {
    HRESULT hr = SLOT(layout, 39, INLINEFN)(layout, object, start, length);
    result("set", hr);
    return hr;
}
/* 範囲と大きさ。 */
static void placed(void) {
    static const DWORD RANGES[][2] = {{0, 1}, {1, 3}, {2, 1}, {3, 2}, {0, 11}, {10, 1}};
    static const DWORD SIZES[][3] = {{0x42200000u, 0x41800000u, 0x41400000u}, {0, 0, 0}, {0x41000000u, 0x42480000u, 0x42200000u}, {0x41000000u, 0x41800000u, 0x42480000u}, {0x41000000u, 0x41800000u, 0xc1000000u}};
    DWORD i;
    for (i = 0; i < COUNT(RANGES); i++) {
        Object object = object_of(1, 0x42200000u, 0x41800000u, 0x41400000u);
        void *layout = words(0x447a0000u);
        set_object(layout, &object, RANGES[i][0], RANGES[i][1]);
        counted(&object);
        shown("range", layout);
        counted(&object);
        release(layout);
        add_field("references ", object.references);
        flush();
    }
    for (i = 0; i < COUNT(SIZES); i++) {
        Object object = object_of(2, SIZES[i][0], SIZES[i][1], SIZES[i][2]);
        void *layout = words(0x447a0000u);
        set_object(layout, &object, 3, 2);
        counted(&object);
        shown("size", layout);
        counted(&object);
        release(layout);
    }
}
/* 折り返し: 幅が足りない所と、折り返せる条件。 */
static void wrapped(void) {
    static const DWORD CONDITIONS[][2] = {{0, 0}, {1, 1}, {2, 2}, {3, 3}, {2, 0}, {0, 2}};
    static const DWORD WIDTHS[] = {0x42200000u, 0x42800000u, 0x42c80000u};
    DWORD i, k;
    for (i = 0; i < COUNT(CONDITIONS); i++) {
        for (k = 0; k < COUNT(WIDTHS); k++) {
            Object object = object_of(3, 0x42200000u, 0x41800000u, 0x41400000u);
            void *layout;
            object.before = CONDITIONS[i][0];
            object.after = CONDITIONS[i][1];
            layout = words(WIDTHS[k]);
            set_object(layout, &object, 3, 2);
            counted(&object);
            add_field("conditions ", i);
            flush();
            shown("wrap", layout);
            counted(&object);
            release(layout);
        }
    }
}
/* 幅を超えるオブジェクトの後の必ず折り返す条件と、続く空白。 */
static void overflowing(void) {
    static const DWORD CONDITIONS[][2] = {{0, 0}, {0, 3}, {3, 3}};
    static const DWORD WRAPPINGS[] = {0, 3, 4};
    DWORD i, k;
    for (i = 0; i < COUNT(CONDITIONS); i++) {
        for (k = 0; k < COUNT(WRAPPINGS); k++) {
            Object object = object_of(3, 0x42200000u, 0x41800000u, 0x41400000u);
            void *layout;
            object.before = CONDITIONS[i][0];
            object.after = CONDITIONS[i][1];
            layout = words(0x41800000u);
            SLOT(layout, 5, WRAPFN)(layout, WRAPPINGS[k]);
            set_object(layout, &object, 3, 2);
            add_field("overflowing ", i);
            add_field(" wrapping ", WRAPPINGS[k]);
            flush();
            metrics_and_lines("overflowing", layout);
            clusters("overflowing", layout);
            release(layout);
        }
    }
}
/* 前で折り返せないオブジェクトが行の幅を超えて、続く空白が在る。 */
static void glued(void) {
    static const DWORD CONDITIONS[][2] = {{2, 0}, {2, 3}};
    static const DWORD WRAPPINGS[] = {0, 3, 4};
    DWORD i, k;
    for (i = 0; i < COUNT(CONDITIONS); i++) {
        for (k = 0; k < COUNT(WRAPPINGS); k++) {
            Object object = object_of(3, 0x42200000u, 0x41800000u, 0x41400000u);
            void *layout;
            object.before = CONDITIONS[i][0];
            object.after = CONDITIONS[i][1];
            layout = words(0x41800000u);
            SLOT(layout, 5, WRAPFN)(layout, WRAPPINGS[k]);
            set_object(layout, &object, 1, 1);
            add_field("glued ", i);
            add_field(" wrapping ", WRAPPINGS[k]);
            flush();
            metrics_and_lines("glued", layout);
            clusters("glued", layout);
            release(layout);
        }
    }
}
/* 幅を超える単語の後の改行と、続く空白。 */
static void hard_broken(void) {
    static const WCHAR TEXT[] = {'a', 'b', '\n', ' ', 'c', 'd'};
    static const DWORD WRAPPINGS[] = {0, 3, 4};
    DWORD k;
    for (k = 0; k < COUNT(WRAPPINGS); k++) {
        void *format = gothic(0x41800000u), *layout = NULL;
        SLOT(factory, 18, LAYOUTFN)(factory, TEXT, COUNT(TEXT), format, 0x41000000u, 0x43480000u, &layout);
        release(format);
        SLOT(layout, 5, WRAPFN)(layout, WRAPPINGS[k]);
        add_field("hard wrapping ", WRAPPINGS[k]);
        flush();
        metrics_and_lines("hard", layout);
        clusters("hard", layout);
        release(layout);
    }
}
/* 方法の失敗。 */
static void failed(void) {
    DWORD i;
    for (i = 1; i <= 3; i++) {
        Object object = object_of(4, 0x42200000u, 0x41800000u, 0x41400000u);
        void *layout = words(0x447a0000u);
        object.failing = i;
        set_object(layout, &object, 1, 2);
        counted(&object);
        shown("failing", layout);
        counted(&object);
        release(layout);
    }
}
/* 一つのオブジェクトを二つの範囲に据え、二つのオブジェクトを据える。外す。 */
static void shared(void) {
    Object first = object_of(5, 0x42200000u, 0x41800000u, 0x41400000u), second = object_of(6, 0x41200000u, 0x42000000u, 0x41c00000u);
    void *layout = words(0x447a0000u);
    set_object(layout, &first, 0, 1);
    counted(&first);
    counted(&second);
    set_object(layout, &first, 4, 2);
    counted(&first);
    counted(&second);
    set_object(layout, &second, 8, 1);
    counted(&first);
    counted(&second);
    shown("shared", layout);
    counted(&first);
    counted(&second);
    set_object(layout, NULL, 4, 2);
    counted(&first);
    counted(&second);
    shown("removed", layout);
    counted(&first);
    counted(&second);
    release(layout);
    add_field("references ", first.references);
    add_field("/", second.references);
    flush();
}
/* 切り詰め: 印の有る行と無い行。 */
static void trimmed(void) {
    static const DWORD GRANULARITIES[] = {1, 2};
    static const DWORD WIDTHS[] = {0x42200000u, 0x42800000u, 0x42c80000u, 0x447a0000u};
    DWORD i, k, signed_;
    for (i = 0; i < COUNT(GRANULARITIES); i++) {
        for (signed_ = 0; signed_ < 2; signed_++) {
            for (k = 0; k < COUNT(WIDTHS); k++) {
                Object sign = object_of(7, 0x41a00000u, 0x41800000u, 0x41400000u);
                void *layout = words(WIDTHS[k]);
                DWORD trimming[3];
                trimming[0] = GRANULARITIES[i];
                trimming[1] = trimming[2] = 0;
                SLOT(layout, 5, WRAPFN)(layout, 1);
                result("trimming", SLOT(layout, 9, TRIMFN)(layout, trimming, signed_ ? &sign : NULL));
                counted(&sign);
                shown("trimmed", layout);
                counted(&sign);
                release(layout);
                add_field("references ", sign.references);
                flush();
            }
        }
    }
}

/* 前後が字のまとまりに据えたときの、折り返せる条件。 */
static void between(void) {
    static const DWORD CONDITIONS[][2] = {{0, 0}, {1, 1}, {2, 2}, {3, 3}, {1, 2}, {2, 1}};
    static const DWORD PLACES[] = {1, 3, 4};
    DWORD i, k;
    for (i = 0; i < COUNT(CONDITIONS); i++) {
        for (k = 0; k < COUNT(PLACES); k++) {
            Object object = object_of(8, 0x41000000u, 0x41800000u, 0x41400000u);
            void *layout;
            object.before = CONDITIONS[i][0];
            object.after = CONDITIONS[i][1];
            layout = words(0x447a0000u);
            set_object(layout, &object, PLACES[k], 1);
            counted(&object);
            add_field("conditions ", i);
            add_field(" at ", PLACES[k]);
            flush();
            shown("between", layout);
            counted(&object);
            release(layout);
        }
    }
}
typedef HRESULT(WINAPI *FLAGFN)(void *self, BOOL value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *RANGEGAPFN)(void *self, DWORD leading, DWORD trailing, DWORD least, DWORD start, DWORD length);
typedef HRESULT(WINAPI *OBJECTAT)(void *self, DWORD position, void **object, DWORD *range);
/* 隣り合う範囲、線と字の間隔と描画の効果の掛かるオブジェクト。 */
static void styled_over(void) {
    static Object first, second;
    /* 描画の効果は番地が描き手に渡って書かれるので、決まった番地に置く。 */
    Object *effect = VirtualAlloc((void *)0x20000000, 0x1000, 0x3000, 4);
    first = object_of(9, 0x41a00000u, 0x41800000u, 0x41400000u);
    second = object_of(10, 0x41a00000u, 0x41800000u, 0x41400000u);
    *effect = object_of(11, 0, 0, 0);
    void *layout = words(0x447a0000u);
    set_object(layout, &first, 3, 1);
    counted(&first);
    counted(&second);
    counted(effect);
    set_object(layout, &first, 4, 1);
    counted(&first);
    counted(&second);
    counted(effect);
    shown("adjacent same", layout);
    counted(&first);
    counted(&second);
    counted(effect);
    set_object(layout, &second, 4, 1);
    counted(&first);
    counted(&second);
    counted(effect);
    shown("adjacent other", layout);
    counted(&first);
    counted(&second);
    counted(effect);
    release(layout);
    layout = words(0x447a0000u);
    set_object(layout, &first, 3, 2);
    counted(&first);
    counted(&second);
    counted(effect);
    result("under", SLOT(layout, 36, FLAGFN)(layout, 1, 0, 11));
    counted(&first);
    counted(&second);
    counted(effect);
    result("strike", SLOT(layout, 37, FLAGFN)(layout, 1, 0, 11));
    counted(&first);
    counted(&second);
    counted(effect);
    result("effect", SLOT(layout, 38, INLINEFN)(layout, effect, 3, 2));
    counted(&first);
    counted(&second);
    counted(effect);
    result("gap", SLOT(layout, 69, SPACEDFN)(layout, 0x40000000u, 0x40400000u, 0, 3, 2));
    counted(&first);
    counted(&second);
    counted(effect);
    shown("lined", layout);
    counted(&first);
    counted(&second);
    counted(effect);
    release(layout);
    add_field("references ", first.references);
    add_field("/", second.references);
    add_field("/", effect->references);
    flush();
}
/* 区切りの文字と高さで切り詰めた行、揃えた行の印と、印の失敗。 */
static void trimmed_more(void) {
    static const DWORD DELIMITERS[][2] = {{0x20, 1}, {0x20, 2}, {0x63, 1}};
    static const DWORD WIDTHS[] = {0x42200000u, 0x42800000u};
    DWORD i, k, signed_;
    for (i = 0; i < COUNT(DELIMITERS); i++) {
        for (signed_ = 0; signed_ < 2; signed_++) {
            for (k = 0; k < COUNT(WIDTHS); k++) {
                Object sign = object_of(12, 0x41a00000u, 0x41800000u, 0x41400000u);
                void *layout = words(WIDTHS[k]);
                DWORD trimming[3];
                trimming[0] = 1;
                trimming[1] = DELIMITERS[i][0];
                trimming[2] = DELIMITERS[i][1];
                SLOT(layout, 5, WRAPFN)(layout, 1);
                result("trimming", SLOT(layout, 9, TRIMFN)(layout, trimming, signed_ ? &sign : NULL));
                counted(&sign);
                shown("delimited", layout);
                counted(&sign);
                release(layout);
            }
        }
    }
    for (signed_ = 0; signed_ < 2; signed_++) {
        for (i = 0; i < 3; i++) {
            Object sign = object_of(13, 0x41a00000u, 0x41800000u, 0x41400000u);
            void *format = gothic(0x41800000u), *layout = NULL;
            DWORD trimming[3] = {1, 0, 0};
            SLOT(factory, 18, LAYOUTFN)(factory, SPACE_WORDS, COUNT(SPACE_WORDS), format, 0x42200000u, i == 0 ? 0x41a00000u : 0x42200000u, &layout);
            release(format);
            SLOT(layout, 3, WRAPFN)(layout, i == 2 ? 1 : 0);
            SLOT(layout, 9, TRIMFN)(layout, trimming, signed_ ? &sign : NULL);
            add_field("tall ", i);
            flush();
            shown("tall", layout);
            counted(&sign);
            release(layout);
        }
    }
    for (i = 1; i <= 3; i++) {
        Object sign = object_of(14, 0x41a00000u, 0x41800000u, 0x41400000u);
        void *layout = words(0x42800000u);
        DWORD trimming[3] = {1, 0, 0};
        sign.failing = i;
        SLOT(layout, 5, WRAPFN)(layout, 1);
        result("trimming", SLOT(layout, 9, TRIMFN)(layout, trimming, &sign));
        counted(&sign);
        shown("failing sign", layout);
        counted(&sign);
        release(layout);
    }
}

typedef HRESULT(WINAPI *WIDTHFN)(void *self, DWORD width);
typedef HRESULT(WINAPI *TRIMGETFN)(void *self, DWORD *trimming, void **sign);
/* 置き直す契機: 寸法を読んだ後に性質を変えて、また読む。 */
static void changed(void) {
    Object object = object_of(15, 0x42200000u, 0x41800000u, 0x41400000u);
    void *layout = words(0x447a0000u);
    DWORD trimming[3] = {1, 0, 0};
    set_object(layout, &object, 3, 2);
    counted(&object);
    metrics_and_lines("changed first", layout);
    counted(&object);
    metrics_and_lines("changed again", layout);
    counted(&object);
    result("width", SLOT(layout, 28, WIDTHFN)(layout, 0x42c80000u));
    counted(&object);
    metrics_and_lines("changed width", layout);
    counted(&object);
    result("height", SLOT(layout, 29, WIDTHFN)(layout, 0x42c80000u));
    counted(&object);
    metrics_and_lines("changed height", layout);
    counted(&object);
    result("wrapping", SLOT(layout, 5, WRAPFN)(layout, 1));
    counted(&object);
    metrics_and_lines("changed wrapping", layout);
    counted(&object);
    result("under", SLOT(layout, 36, FLAGFN)(layout, 1, 0, 1));
    counted(&object);
    metrics_and_lines("changed under", layout);
    counted(&object);
    result("size", SLOT(layout, 35, RANGEDFN)(layout, 0x41a00000u, 0, 1));
    counted(&object);
    metrics_and_lines("changed size", layout);
    counted(&object);
    result("trimming", SLOT(layout, 9, TRIMFN)(layout, trimming, NULL));
    counted(&object);
    metrics_and_lines("changed trimming", layout);
    counted(&object);
    release(layout);
    add_field("references ", object.references);
    flush();
    layout = words(0x447a0000u);
    set_object(layout, &object, 3, 2);
    counted(&object);
    draw("drawn first", layout, 0, 0);
    counted(&object);
    release(layout);
}
/* 形式に据えた印と、そこから作るレイアウト。 */
static void from_format(void) {
    Object sign = object_of(16, 0x41a00000u, 0x41800000u, 0x41400000u);
    void *format = gothic(0x41800000u), *layout = NULL, *got = NULL;
    DWORD trimming[3] = {1, 0, 0}, read[3] = {0, 0, 0};
    result("trimming", SLOT(format, 9, TRIMFN)(format, trimming, &sign));
    counted(&sign);
    result("get", SLOT(format, 17, TRIMGETFN)(format, read, &got));
    counted(&sign);
    add_field("same ", got == &sign);
    flush();
    if (got) {
        release(got);
    }
    result("again", SLOT(format, 9, TRIMFN)(format, trimming, &sign));
    counted(&sign);
    SLOT(factory, 18, LAYOUTFN)(factory, SPACE_WORDS, COUNT(SPACE_WORDS), format, 0x42800000u, 0x43480000u, &layout);
    add_field("references ", sign.references);
    flush();
    release(format);
    SLOT(layout, 5, WRAPFN)(layout, 1);
    shown("from format", layout);
    counted(&sign);
    got = NULL;
    result("get", SLOT(layout, 17, TRIMGETFN)(layout, read, &got));
    counted(&sign);
    add_field("same ", got == &sign);
    flush();
    if (got) {
        release(got);
    }
    result("remove", SLOT(layout, 9, TRIMFN)(layout, trimming, NULL));
    counted(&sign);
    shown("unsigned", layout);
    counted(&sign);
    release(layout);
    add_field("references ", sign.references);
    flush();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwinline");
    placed();
    wrapped();
    overflowing();
    glued();
    hard_broken();
    failed();
    shared();
    trimmed();
    between();
    styled_over();
    trimmed_more();
    changed();
    from_format();
    put("dwinline: done\r\n");
    ExitProcess(42);
}
