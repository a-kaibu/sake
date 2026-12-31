/*
 * DirectWrite のレイアウトの字詰め (カーニング) を調べるゲスト。
 */
#include "dwrender.h"

typedef HRESULT(WINAPI *CLUSTERFN)(void *self, void *clusters, DWORD room, DWORD *count);
typedef HRESULT(WINAPI *RANGEFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SPACEDFN4)(void *self, DWORD leading, DWORD trailing, DWORD least, DWORD start, DWORD length);

static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const WCHAR VERDANA[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
static const WCHAR MSSANS[] = {'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'a', 'n', 's', ' ', 'S', 'e', 'r', 'i', 'f', 0};
static const WCHAR PGOTHIC[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR MEIRYO[] = {'M', 'e', 'i', 'r', 'y', 'o', 0};
static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};

typedef struct {
    const WCHAR *family;
    DWORD weight, style, size;
    const WCHAR *locale;
} Kind;
static const Kind KINDS[] = {
    {SEGOE, 400, 0, 0x41800000u, ENGLISH},  {SEGOE, 400, 0, 0x42c80000u, ENGLISH}, {SEGOE, 400, 0, 0x41280000u, ENGLISH},  {SEGOE, 700, 0, 0x42000000u, ENGLISH},
    {SEGOE, 400, 2, 0x42000000u, ENGLISH},  {VERDANA, 400, 0, 0x42000000u, ENGLISH}, {VERDANA, 700, 0, 0x42000000u, ENGLISH}, {MSSANS, 400, 0, 0x42000000u, ENGLISH},
    {GOTHIC, 400, 0, 0x42000000u, ENGLISH}, {PGOTHIC, 400, 0, 0x42000000u, JAPANESE}, {SEGOE, 700, 2, 0x42000000u, ENGLISH},  {SEGOE, 600, 0, 0x42000000u, ENGLISH},
    {SEGOE, 300, 0, 0x42000000u, ENGLISH},  {MEIRYO, 400, 0, 0x42000000u, JAPANESE},
};

/* 参照の増減を出さない効果。 */
static HRESULT WINAPI quiet_query(void *self, const void *iid, void **got) {
    (void)self;
    (void)iid;
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI quiet_count(void *self) {
    (void)self;
    return 2;
}
static const void *const QUIET_METHODS[] = {(const void *)quiet_query, (const void *)quiet_count, (const void *)quiet_count};
/* 効果の番地は出力に出るので、決まった番地に置く (exe の番地は Windows の実行ごとに変わる)。 */
IMPORT void *WINAPI VirtualAlloc(void *address, DWORD size, DWORD type, DWORD protect);
static void *quiet(void) {
    static const void **placed;
    if (placed == NULL) {
        placed = VirtualAlloc((void *)0x20000000, 0x1000, 0x3000, 4);
        placed[0] = QUIET_METHODS;
    }
    return (void *)placed;
}

static const WCHAR T_PAIRS[] = {'A', 'V', 'A', 'T', 'A', 'R', ' ', 'T', 'o', '.', ' ', 'T', 'y', ',', ' ', 'y', '.', ' ', 'L', 'T', ' ', 'P', '.', ' ', 'r', '.'};
static const WCHAR T_MORE[] = {'W', 'a', 'V', 'e', 'Y', 'o', 'F', '.', 'r', ',', 'f', 'j', 'f', 'f', 'i', 'T', '\'', 'J', '"', 'A', '(', 'j', ')', '1', '1', '7', '4'};
static const WCHAR T_SPACE[] = {'A', ' ', 'V', ' ', 'T', ' ', '.', ' ', 'A'};
static const WCHAR T_BREAK[] = {'T', 'o', '\n', 'V', 'A', '\t', 'A', 'V', 0xAD, 'A', 0x200B, 'V', 'A', 0x3000, 'V', 0xA0, 'A'};
static const WCHAR T_WIDE[] = {0x3042, 0x3001, 0x300C, 0x30A2, 0x30A4, 0x3002, 0xFF08, 'A', 'V', 0x0391, 0x03A5, 0x0413, 0x0414, 0x0422, 0x043E};
static const WCHAR T_MARK[] = {'A', 0x0301, 'V', 'T', 'o', 0x0301, 'e', 0x0301, 'V', 0x0323, 'A'};
static const Sample TEXTS[] = {SAMPLE("pairs", T_PAIRS), SAMPLE("more", T_MORE), SAMPLE("space", T_SPACE), SAMPLE("break", T_BREAK), SAMPLE("wide", T_WIDE), SAMPLE("mark", T_MARK)};

static void *format_of(const Kind *kind) {
    void *got = NULL;
    SLOT(factory, 15, FORMATFN)(factory, kind->family, NULL, kind->weight, kind->style, 5, kind->size, kind->locale, &got);
    return got;
}

static void widths(const char *what, DWORD kind, const char *text, void *layout) {
    static DWORD found[2 * 64];
    DWORD count = 0, i;
    HRESULT hr = SLOT(layout, 62, CLUSTERFN)(layout, found, 64, &count);
    add(what);
    add_field(" ", kind);
    add(" ");
    add(text);
    add_field(" hr=", (DWORD)hr);
    for (i = 0; i < count; i++) {
        add(" ");
        add_hex(found[2 * i], 8);
        add("/");
        add_hex(found[2 * i + 1], 8);
    }
    flush();
}

static void *laid_of(void *format, const Sample *text) {
    void *layout = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, text->units, text->length, format, 0x44fa0000u, 0x42c80000u, &layout);
    return layout;
}

static void one(DWORD k) {
    void *format = format_of(&KINDS[k]);
    DWORD t;
    for (t = 0; t < COUNT(TEXTS); t++) {
        /* かなと漢字、欧文の書体の全角の空白は、代わりの書体が sake の機械に無い。 */
        if (t == 4 || (t == 3 && k < 8)) {
            continue;
        }
        void *layout = laid_of(format, &TEXTS[t]);
        widths("plain", k, TEXTS[t].name, layout);
        release(layout);
    }
    {
        /* 組の中の範囲の境と、字の間隔。 */
        static const WCHAR SPLIT[] = {'A', 'V', 'A', 'V', 'A', 'V', 'A', 'V', 'A', 'V'};
        static const Sample S = SAMPLE("split", SPLIT);
        static const char *const NAMES[] = {"none", "weight", "size", "underline", "strike", "locale", "effect", "spacing", "family", "stretch", "typography"};
        DWORD n;
        for (n = 0; n < 10; n++) {
            /* 太さと幅の違う Segoe UI は sake の機械に無い。 */
            if (n == 1 || n == 9) {
                continue;
            }
            void *layout = laid_of(format, &S);
            if (n == 1) SLOT(layout, 32, RANGEFN)(layout, 500, 1, 1);
            if (n == 2) SLOT(layout, 35, RANGEFN)(layout, 0x41a00000u, 3, 1);
            if (n == 3) SLOT(layout, 36, RANGEFN)(layout, 1, 1, 2);
            if (n == 4) SLOT(layout, 37, RANGEFN)(layout, 1, 3, 2);
            if (n == 5) SLOT(layout, 41, RANGEFN)(layout, (DWORD)JAPANESE, 1, 2);
            if (n == 6) SLOT(layout, 38, RANGEFN)(layout, (DWORD)quiet(), 1, 2);
            if (n == 7) SLOT(layout, 69, SPACEDFN4)(layout, 0, 0x3f800000u, 0, 1, 1);
            if (n == 8) SLOT(layout, 31, RANGEFN)(layout, (DWORD)VERDANA, 1, 1);
            if (n == 9) SLOT(layout, 34, RANGEFN)(layout, 3, 1, 1);
            widths(NAMES[n], k, "split", layout);
            draw(NAMES[n], layout, 0, 0);
            release(layout);
        }
    }
    release(format);
}

static void compatible(DWORD k) {
    void *format = format_of(&KINDS[k]);
    DWORD t, natural;
    for (natural = 0; natural < 2; natural++) {
        for (t = 0; t < 2; t++) {
            void *layout = NULL;
            SLOT(factory, 19, GDILAYOUTFN)(factory, TEXTS[t].units, TEXTS[t].length, format, 0x44fa0000u, 0x42c80000u, 0x3f800000u, NULL, natural, &layout);
            if (layout != NULL) {
                widths(natural ? "natural" : "classic", k, TEXTS[t].name, layout);
                release(layout);
            }
        }
    }
    release(format);
}

void entry(void) {
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwkern");
    for (k = 0; k < 10; k++) {
        if (k == 3 || k == 4 || k == 6) {
            continue;
        }
        one(k);
    }
    for (k = 0; k < 10; k++) {
        if (k == 3 || k == 4 || k == 6) {
            continue;
        }
        compatible(k);
    }
    put("dwkern: done\r\n");
    ExitProcess(42);
}
