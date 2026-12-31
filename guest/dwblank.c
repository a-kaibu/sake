/*
 * DirectWrite で太く模倣した書体の空白の送りのゲスト。
 */
#include "dwrender.h"

typedef HRESULT(WINAPI *CLUSTERFN)(void *self, void *clusters, DWORD room, DWORD *count);
typedef HRESULT(WINAPI *RANGEFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SPACEDFN4)(void *self, DWORD leading, DWORD trailing, DWORD least, DWORD start, DWORD length);

static const WCHAR MSSANS[] = {'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'a', 'n', 's', ' ', 'S', 'e', 'r', 'i', 'f', 0};
static const WCHAR PGOTHIC[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};

typedef struct {
    const WCHAR *family;
    DWORD weight, style, size;
    const WCHAR *locale;
} Kind;

static const WCHAR T[] = {0x41, 0x20, 0x41, 0xa0, 0x41, 0x2000, 0x41, 0x2001, 0x41, 0x2002, 0x41, 0x2003, 0x41, 0x2004, 0x41, 0x2005, 0x41, 0x2006, 0x41, 0x2007, 0x41, 0x2008, 0x41, 0x2009, 0x41, 0x200a, 0x41, 0x200b, 0x41, 0x200c, 0x41, 0x200d, 0x41, 0xad, 0x41, 0x2e, 0x41};
static const WCHAR UIGOTHIC[] = {'M', 'S', ' ', 'U', 'I', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const Kind BOLDS[] = {
    {GOTHIC, 700, 0, 0x42000000u, ENGLISH}, {GOTHIC, 700, 2, 0x42000000u, ENGLISH}, {GOTHIC, 400, 2, 0x42000000u, ENGLISH}, {GOTHIC, 600, 0, 0x42c80000u, ENGLISH},
    {PGOTHIC, 700, 0, 0x42000000u, JAPANESE}, {UIGOTHIC, 700, 0, 0x41800000u, ENGLISH}, {MSSANS, 700, 0, 0x42000000u, ENGLISH}, {MSSANS, 700, 2, 0x41800000u, ENGLISH},
    {MSSANS, 400, 0, 0x42000000u, ENGLISH}, {GOTHIC, 400, 0, 0x42000000u, ENGLISH},
};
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

void entry(void) {
    DWORD k;
    static const Sample S = SAMPLE("spaces", T);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwblank");
    for (k = 0; k < COUNT(BOLDS); k++) {
        void *format = format_of(&BOLDS[k]);
        void *layout = laid_of(format, &S);
        widths("plain", k, "spaces", layout);
        release(layout);
        release(format);
    }
    put("dwblank: done\r\n");
    ExitProcess(42);
}
