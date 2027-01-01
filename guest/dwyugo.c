/*
 * Segoe UI と集まりに無い家族に日本語の混じるレイアウトと、Yu Gothic UI のレイアウト: 文字のまとまり、行と全体の寸法、描くグリフの並び。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

typedef HRESULT(WINAPI *CLUSTERFN)(void *self, void *clusters, DWORD room, DWORD *count);
typedef HRESULT(WINAPI *RANGEFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SPACEDFN4)(void *self, DWORD leading, DWORD trailing, DWORD least, DWORD start, DWORD length);

static const WCHAR NONE[] = {'N', 'o', ' ', 'S', 'u', 'c', 'h', ' ', 'F', 'a', 'c', 'e', 0};
static const WCHAR YUGOTHIC[] = {'Y', 'u', ' ', 'G', 'o', 't', 'h', 'i', 'c', ' ', 'U', 'I', 0};
static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};
typedef struct {
    const WCHAR *family;
    DWORD weight, style, size;
    const WCHAR *locale;
} Kind;
static const Kind KINDS[] = {
    {SEGOE, 400, 0, 0x41800000u, ENGLISH}, {SEGOE, 400, 0, 0x42000000u, JAPANESE}, {NONE, 400, 0, 0x41800000u, ENGLISH}, {NONE, 400, 0, 0x42000000u, JAPANESE},
    {YUGOTHIC, 400, 0, 0x42000000u, ENGLISH},
};
static const WCHAR T_KANA[] = {0x3042, 0x3044, ' ', 'a', 'b', 0x3002};
static const WCHAR T_HAN[] = {0x6F22, 0x5B57, 0x4E2D, '1', 0x30AB, 0x30CA, 0xFF21};
static const WCHAR T_WRAPPED[] = {'h', 'i', '\n', 0x65E5, 0x672C, 0x8A9E};
static const Sample TEXTS[] = {SAMPLE("kana", T_KANA), SAMPLE("han", T_HAN), SAMPLE("lines", T_WRAPPED)};
typedef HRESULT(WINAPI *LINEFN)(void *self, void *lines, DWORD room, DWORD *count);
typedef HRESULT(WINAPI *SIZEFN)(void *self, void *metrics);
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

static void sizes(void *layout) {
    static DWORD line[6 * 4], text[9];
    DWORD j;
    DWORD count = 0, i;
    SLOT(layout, 59, LINEFN)(layout, line, 4, &count);
    add_field("lines ", count);
    for (j = 0; j < count && j < 4; j++)
        for (i = 0; i < 6; i++) {
            add(" ");
            add_hex(line[6 * j + i], 8);
        }
    flush();
    SLOT(layout, 60, SIZEFN)(layout, text);
    add("metrics");
    for (i = 0; i < 9; i++) {
        add(" ");
        add_hex(text[i], 8);
    }
    flush();
}

void entry(void) {
    DWORD k, t;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwyugo");
    for (k = 0; k < COUNT(KINDS); k++) {
        void *format = format_of(&KINDS[k]);
        for (t = 0; t < COUNT(TEXTS); t++) {
            void *layout = laid_of(format, &TEXTS[t]);
            widths("plain", k, TEXTS[t].name, layout);
            sizes(layout);
            draw("plain", layout, 0, 0);
            release(layout);
        }
        release(format);
    }
    put("dwyugo: done\r\n");
    ExitProcess(42);
}
