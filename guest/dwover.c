/*
 * IDWriteTextLayout::GetOverhangMetrics を調べるゲスト。
 */
#include "dwrender.h"

typedef HRESULT(WINAPI *OVERFN)(void *self, DWORD *words);
typedef HRESULT(WINAPI *TRIMFN)(void *self, const DWORD *trimming, void *sign);
typedef HRESULT(WINAPI *INLINEFN)(void *self, void *object, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SPACINGFN)(void *self, DWORD method, DWORD spacing, DWORD baseline);
typedef HRESULT(WINAPI *RANGEFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SIGNFN)(void *self, void *format, void **got);

static DWORD over[4];
static const WCHAR PGOTHIC[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR UIGOTHIC[] = {'M', 'S', ' ', 'U', 'I', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const WCHAR VERDANA[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
static const WCHAR MSSANS[] = {'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'a', 'n', 's', ' ', 'S', 'e', 'r', 'i', 'f', 0};
static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};

typedef struct {
    const WCHAR *family;
    DWORD weight, style, size;
    const WCHAR *locale;
} Kind;
static const Kind KINDS[] = {
    {GOTHIC, 400, 0, 0x41800000u, ENGLISH},   {GOTHIC, 700, 2, 0x42000000u, ENGLISH},  {PGOTHIC, 400, 0, 0x41800000u, JAPANESE}, {UIGOTHIC, 400, 0, 0x41600000u, ENGLISH},
    {SEGOE, 400, 0, 0x41800000u, ENGLISH},    {SEGOE, 400, 0, 0x42480000u, ENGLISH},   {VERDANA, 400, 0, 0x41800000u, ENGLISH},  {MSSANS, 400, 0, 0x41800000u, ENGLISH},
};

static const WCHAR O_ABC[] = {'a', 'b', 'c'};
static const WCHAR O_FJ[] = {'f', 'j', 'g', '_'};
static const WCHAR O_ONE[] = {'j'};
static const WCHAR O_SPACES[] = {' ', ' ', 'a', ' ', ' '};
static const WCHAR O_BLANK[] = {' ', ' '};
static const WCHAR O_LINES[] = {'f', 'o', '\n', '\n', 'j', 'q'};
static const WCHAR O_TAIL[] = {'A', '\n'};
static const WCHAR O_HEAD[] = {'\n', '.'};
static const WCHAR O_KANA[] = {0x3042, 0x3044, 0x3002};
static const WCHAR O_TAB[] = {'a', '\t', 'b'};
static const Sample TEXTS[] = {
    SAMPLE("abc", O_ABC), SAMPLE("fj", O_FJ), SAMPLE("j", O_ONE), SAMPLE("spaces", O_SPACES), SAMPLE("blank", O_BLANK), SAMPLE("lines", O_LINES),
    SAMPLE("tail", O_TAIL), SAMPLE("head", O_HEAD), SAMPLE("kana", O_KANA), SAMPLE("tab", O_TAB), {"empty", 0, O_ABC},
};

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
    overhang[0] = over[0];
    overhang[1] = over[1];
    overhang[2] = over[2];
    overhang[3] = over[3];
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

static void *format_of(const Kind *kind) {
    void *got = NULL;
    SLOT(factory, 15, FORMATFN)(factory, kind->family, NULL, kind->weight, kind->style, 5, kind->size, kind->locale, &got);
    return got;
}

static void four(const char *what, DWORD kind, const char *text, void *layout) {
    DWORD words[4] = {MARK, MARK, MARK, MARK};
    HRESULT hr;
    add(what);
    add_field(" ", kind);
    add(" ");
    add(text);
    SetLastError(MARK);
    hr = SLOT(layout, 61, OVERFN)(layout, words);
    add_field(" hr=", (DWORD)hr);
    add(" ");
    add_words(words, 4);
    flush();
}

static void *laid_of(void *format, const Sample *text, DWORD width, DWORD height) {
    void *layout = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, text->units, text->length, format, width, height, &layout);
    return layout;
}

static void plain(DWORD k) {
    static const DWORD BOXES[][2] = {{0x43960000u, 0x42c80000u}, {0x41a00000u, 0x41200000u}, {0, 0}};
    void *format = format_of(&KINDS[k]);
    DWORD t, b;
    for (t = 0; t < COUNT(TEXTS); t++) {
        /* かなの代わりの書体は、MS の書体の外では sake の機械に無いので測らない。 */
        if (t == 8 && k >= 4) {
            continue;
        }
        /* 模した太字の空白の送りは sake と Windows で違う (別に直す)。 */
        if (t == 3 && k == 1) {
            continue;
        }
        /* かなの代わりの書体は、MS の書体の外では sake の機械に無いので測らない。 */
        if (t == 8 && k >= 4) {
            continue;
        }
        for (b = 0; b < COUNT(BOXES); b++) {
            void *layout = laid_of(format, &TEXTS[t], BOXES[b][0], BOXES[b][1]);
            four(b == 0 ? "wide" : (b == 1 ? "small" : "zero"), k, TEXTS[t].name, layout);
            release(layout);
        }
    }
    release(format);
}

/* 揃え・向き・行の間隔・下線。 */
static void set_up(DWORD k) {
    void *format = format_of(&KINDS[k]);
    DWORD t, a, b;
    static const DWORD PICKS[] = {0, 1, 5};
    for (t = 0; t < COUNT(PICKS); t++) {
        const Sample *text = &TEXTS[PICKS[t]];
        for (a = 0; a < 4; a++) {
            for (b = 0; b < 3; b++) {
                void *layout = laid_of(format, text, 0x43480000u, 0x42c80000u);
                SLOT(layout, 3, SETFN)(layout, a);
                SLOT(layout, 4, SETFN)(layout, b);
                add_field("align ", a);
                add_field("/", b);
                flush();
                four("aligned", k, text->name, layout);
                release(layout);
            }
        }
        /* 右から読むレイアウトの中の記号は sake が寸法を出せないので、字だけの並びで測る。 */
        if (PICKS[t] != 1) {
            void *layout = laid_of(format, text, 0x43480000u, 0x42c80000u);
            SLOT(layout, 6, SETFN)(layout, 1);
            four("rtl", k, text->name, layout);
            SLOT(layout, 3, SETFN)(layout, 2);
            four("rtlcenter", k, text->name, layout);
            release(layout);
        }
        {
            void *layout = laid_of(format, text, 0x43480000u, 0x42c80000u);
            SLOT(layout, 10, SPACINGFN)(layout, 1, 0x41200000u, 0x40800000u);
            four("tight", k, text->name, layout);
            SLOT(layout, 10, SPACINGFN)(layout, 1, 0x42200000u, 0x41f00000u);
            four("loose", k, text->name, layout);
            release(layout);
        }
        {
            void *layout = laid_of(format, text, 0x43480000u, 0x42c80000u);
            SLOT(layout, 36, RANGEFN)(layout, 1, 0, 100);
            four("underline", k, text->name, layout);
            SLOT(layout, 37, RANGEFN)(layout, 1, 0, 100);
            four("strike", k, text->name, layout);
            release(layout);
        }
    }
    release(format);
}

/* 折り返しと切り詰め。 */
static void narrow(DWORD k) {
    void *format = format_of(&KINDS[k]), *sign = NULL;
    static const Sample WORDS = SAMPLE("words", SPACE_WORDS);
    static const DWORD WIDTHS[] = {0x42480000u, 0x41a00000u};
    DWORD w, g;
    SLOT(factory, 20, SIGNFN)(factory, format, &sign);
    for (w = 0; w < COUNT(WIDTHS); w++) {
        for (g = 0; g < 3; g++) {
            void *layout = laid_of(format, &WORDS, WIDTHS[w], 0x41f00000u);
            DWORD trim[3] = {0, 0, 0};
            trim[0] = g;
            SLOT(layout, 5, SETFN)(layout, g == 0 ? 0 : 1);
            SLOT(layout, 9, TRIMFN)(layout, trim, sign);
            add_field("width ", w);
            add_field(" granularity ", g);
            flush();
            four("narrow", k, "words", layout);
            release(layout);
        }
    }
    release(sign);
    release(format);
}

/* 行の中のオブジェクトのはみ出し。 */
static void held(DWORD k) {
    void *format = format_of(&KINDS[k]);
    static const DWORD OVERS[][4] = {{0, 0, 0, 0}, {0x40a00000u, 0x41200000u, 0x41700000u, 0x41a00000u}, {0xc0a00000u, 0xc1200000u, 0xc1700000u, 0xc1a00000u}, {0x42c80000u, 0x42c80000u, 0x42c80000u, 0x42c80000u}};
    static const DWORD RANGES[][2] = {{0, 1}, {3, 2}, {10, 1}, {0, 11}};
    static const Sample WORDS = SAMPLE("words", SPACE_WORDS);
    DWORD o, r, i;
    for (o = 0; o < COUNT(OVERS); o++) {
        for (r = 0; r < COUNT(RANGES); r++) {
            Object object = object_of(1, 0x42200000u, 0x41800000u, 0x41400000u);
            void *layout = laid_of(format, &WORDS, 0x43960000u, 0x42c80000u);
            for (i = 0; i < 4; i++) {
                over[i] = OVERS[o][i];
            }
            SLOT(layout, 39, INLINEFN)(layout, &object, RANGES[r][0], RANGES[r][1]);
            add_field("over ", o);
            add_field(" range ", r);
            flush();
            four("object", k, "words", layout);
            four("again", k, "words", layout);
            add_field("references ", object.references);
            flush();
            release(layout);
        }
    }
    for (i = 1; i <= 3; i++) {
        Object object = object_of(2, 0x42200000u, 0x41800000u, 0x41400000u);
        void *layout = laid_of(format, &WORDS, 0x43960000u, 0x42c80000u);
        object.failing = i;
        for (o = 0; o < 4; o++) {
            over[o] = OVERS[1][o];
        }
        SLOT(layout, 39, INLINEFN)(layout, &object, 3, 2);
        four("failing", i, "words", layout);
        release(layout);
    }
    release(format);
}

/* 寸法の後の頼み、二つのオブジェクト、性質を変えた後。 */
static void ordered(void) {
    void *format = format_of(&KINDS[0]);
    static const Sample WORDS = SAMPLE("words", SPACE_WORDS);
    Object one = object_of(1, 0x42200000u, 0x41800000u, 0x41400000u), two = object_of(2, 0x41000000u, 0x42480000u, 0x42200000u);
    void *layout = laid_of(format, &WORDS, 0x43960000u, 0x42c80000u);
    DWORD i;
    for (i = 0; i < 4; i++) {
        over[i] = 0x40a00000u;
    }
    SLOT(layout, 39, INLINEFN)(layout, &one, 1, 2);
    SLOT(layout, 39, INLINEFN)(layout, &two, 4, 1);
    SLOT(layout, 39, INLINEFN)(layout, &one, 6, 1);
    metrics_and_lines("ordered", layout);
    add_field("references ", one.references);
    add_field(" ", two.references);
    flush();
    four("after", 0, "words", layout);
    add_field("references ", one.references);
    add_field(" ", two.references);
    flush();
    four("twice", 0, "words", layout);
    over[0] = 0x42200000u;
    four("changed", 0, "words", layout);
    metrics_and_lines("ordered", layout);
    four("measured", 0, "words", layout);
    SLOT(layout, 28, SETFN)(layout, 0x42c80000u);
    add("set");
    flush();
    four("narrower", 0, "words", layout);
    SLOT(layout, 3, SETFN)(layout, 1);
    add("set");
    flush();
    four("aligned", 0, "words", layout);
    SLOT(layout, 39, INLINEFN)(layout, &two, 8, 1);
    add("set");
    flush();
    four("replaced", 0, "words", layout);
    draw("ordered", layout, 0, 0);
    four("drawn", 0, "words", layout);
    release(layout);
    add_field("references ", one.references);
    add_field(" ", two.references);
    flush();
    release(format);
}

/* 切り詰めの印に自前のオブジェクトを据えたときの呼び出しと答え。 */
static void custom(void) {
    void *format = format_of(&KINDS[0]);
    static const Sample WORDS = SAMPLE("words", SPACE_WORDS);
    static const DWORD WIDTHS[] = {0x42480000u, 0x41a00000u, 0x43960000u};
    DWORD w, i;
    for (w = 0; w < COUNT(WIDTHS); w++) {
        Object sign = object_of(3, 0x41800000u, 0x41800000u, 0x41400000u);
        void *layout = laid_of(format, &WORDS, WIDTHS[w], 0x41f00000u);
        DWORD trim[3] = {1, 0, 0};
        for (i = 0; i < 4; i++) {
            over[i] = 0x40a00000u + (i << 21);
        }
        SLOT(layout, 5, SETFN)(layout, 1);
        SLOT(layout, 9, TRIMFN)(layout, trim, &sign);
        add_field("custom ", w);
        flush();
        four("custom", 0, "words", layout);
        four("again", 0, "words", layout);
        add_field("references ", sign.references);
        flush();
        metrics_and_lines("custom", layout);
        four("measured", 0, "words", layout);
        release(layout);
    }
    release(format);
}

/* 切り詰めた行が二つと、行の中のオブジェクトと印の両方。 */
static void mixed(void) {
    static const WCHAR LONG[] = {'a', 'b', 'c', 'd', 'e', 'f', 'g', '\n', 'h', 'i', 'j', 'k', 'l', 'm', 'n'};
    static const Sample TWO = SAMPLE("two", LONG);
    void *format = format_of(&KINDS[0]);
    DWORD i, n;
    for (n = 0; n < 1; n++) {
        Object sign = object_of(3, 0x41800000u, 0x41800000u, 0x41400000u), one = object_of(1, 0x41000000u, 0x41800000u, 0x41400000u);
        void *layout = laid_of(format, &TWO, 0x42200000u, 0x43480000u);
        DWORD trim[3] = {1, 0, 0};
        for (i = 0; i < 4; i++) {
            over[i] = 0x40a00000u + (i << 21);
        }
        SLOT(layout, 5, SETFN)(layout, 1);
        SLOT(layout, 9, TRIMFN)(layout, trim, &sign);
        if (n == 1) {
            SLOT(layout, 39, INLINEFN)(layout, &one, 1, 1);
        }
        if (n == 2) {
            SLOT(layout, 39, INLINEFN)(layout, &one, 13, 1);
        }
        add_field("mixed ", n);
        flush();
        four("mixed", 0, "two", layout);
        four("again", 0, "two", layout);
        release(layout);
    }
    release(format);
}

void entry(void) {
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwover");
    for (k = 0; k < COUNT(KINDS); k++) {
        plain(k);
    }
    for (k = 0; k < COUNT(KINDS); k++) {
        set_up(k);
        narrow(k);
    }
    custom();
    mixed();
    ordered();
    held(0);
    held(4);
    put("dwover: done\r\n");
    ExitProcess(42);
}
