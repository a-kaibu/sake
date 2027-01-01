/*
 * 集まりに無い家族の名前を指定したレイアウト: 文字のまとまり、行と全体の寸法、描くグリフの並び。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

typedef HRESULT(WINAPI *CLUSTERFN)(void *self, void *clusters, DWORD room, DWORD *count);
typedef HRESULT(WINAPI *RANGEFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SPACEDFN4)(void *self, DWORD leading, DWORD trailing, DWORD least, DWORD start, DWORD length);

static const WCHAR NONE[] = {'N', 'o', ' ', 'S', 'u', 'c', 'h', ' ', 'F', 'a', 'c', 'e', 0};
static const WCHAR OTHER[] = {'Z', 'z', 'z', 0};
static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};
typedef struct {
    const WCHAR *family;
    DWORD weight, style, size;
    const WCHAR *locale;
} Kind;
static const Kind KINDS[] = {
    {NONE, 400, 0, 0x41800000u, ENGLISH}, {NONE, 400, 0, 0x42000000u, JAPANESE}, {OTHER, 400, 0, 0x42000000u, ENGLISH}, {SEGOE, 400, 0, 0x41800000u, ENGLISH},
};
static const WCHAR T_LATIN[] = {'h', 'e', 'l', 'l', 'o', ' ', 'A', 'V', ' ', '1', '2', '3', '.'};
static const WCHAR T_EMPTY[] = {'a'};
static const WCHAR T_BREAK[] = {'a', '\n'};
static const WCHAR T_MORE[] = {0x00E9, 0x03B1, 0x0416};
static const Sample TEXTS[] = {SAMPLE("latin", T_LATIN), SAMPLE("one", T_EMPTY), SAMPLE("break", T_BREAK), SAMPLE("more", T_MORE)};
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
    begin_fonts("dwabs");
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
    put("dwabs: done\r\n");
    ExitProcess(42);
}
