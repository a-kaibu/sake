/*
 * IDWriteGdiInterop::CreateFontFaceFromHdc: DC に選んだ GDI の書体の実体と、引数の扱いと参照の数え方。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *INTEROPFN)(void *self, void **got);
typedef HRESULT(WINAPI *LOGFONTFN)(void *self, const void *logfont, void **got);
typedef HRESULT(WINAPI *FROMFONTFN)(void *self, void *font, void *logfont, BOOL *system);
typedef HRESULT(WINAPI *FROMFACEFN)(void *self, void *face, void *logfont);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *MADE1)(void *self, void **got);

typedef struct {
    long height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike, charset, out, clip, quality, pitch;
    WCHAR face[32];
} LOGFONT;

static DWORD refs(void *object) {
    SLOT(object, 1, REFFN)(object);
    return SLOT(object, 2, REFFN)(object);
}

static void say(const char *what, DWORD value) {
    add(what);
    add_field("=", value);
    flush();
}

static LOGFONT log_of(const char *face, DWORD weight) {
    LOGFONT log;
    unsigned char *bytes = (unsigned char *)&log;
    DWORD i;
    for (i = 0; i < sizeof(log); i++) {
        bytes[i] = 0;
    }
    log.weight = (long)weight;
    for (i = 0; face[i] != 0; i++) {
        log.face[i] = (WCHAR)(unsigned char)face[i];
    }
    return log;
}


IMPORT void *WINAPI CreateCompatibleDC(void *dc);
IMPORT void *WINAPI CreateFontIndirectW(const void *logfont);
IMPORT void *WINAPI SelectObject(void *dc, void *object);

typedef HRESULT(WINAPI *HDCFN)(void *self, void *dc, void **face);
typedef DWORD(WINAPI *NUMBERFN)(void *self);
typedef HRESULT(WINAPI *FILESOF)(void *self, DWORD *count, void **files);

static void from_dc(void *interop, void *dc, const char *name, DWORD weight, DWORD italic) {
    static LOGFONT log;
    void *face = (void *)MARK, *again = NULL, *files[4] = {0};
    DWORD count = 1;
    HRESULT hr;
    log = log_of(name, weight);
    log.italic = (unsigned char)italic;
    log.charset = 1;
    SelectObject(dc, CreateFontIndirectW(&log));
    SetLastError(1234);
    hr = SLOT(interop, 6, HDCFN)(interop, dc, &face);
    add("hdc ");
    add(name);
    add_field(" ", weight);
    add_field(" ", italic);
    add_field(" hr=", (DWORD)hr);
    flush();
    say("error", GetLastError());
    say("null", face == NULL);
    if (hr != 0) {
        return;
    }
    say("face refs", refs(face));
    say("index", SLOT(face, 5, NUMBERFN)(face));
    say("simulations", SLOT(face, 6, NUMBERFN)(face));
    say("glyphs", SLOT(face, 9, NUMBERFN)(face) & 0xffffu);
    say("files", (DWORD)SLOT(face, 4, FILESOF)(face, &count, files));
    say("file count", count);
    if (files[0] != NULL) {
        release(files[0]);
    }
    SLOT(interop, 6, HDCFN)(interop, dc, &again);
    say("same face", again == face);
    say("face refs twice", refs(face));
    say("factory", refs(factory));
    say("interop", refs(interop));
    release(again);
    release(face);
    say("factory after", refs(factory));
}

void entry(void) {
    void *interop = NULL, *face = (void *)MARK;
    void *dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwhdc");
    SLOT(factory, 17, INTEROPFN)(factory, &interop);
    dc = CreateCompatibleDC(NULL);
    SetLastError(1234);
    say("null dc", (DWORD)SLOT(interop, 6, HDCFN)(interop, NULL, &face));
    say("null dc out", face == NULL);
    say("null dc error", GetLastError());
    face = (void *)MARK;
    say("bad dc", (DWORD)SLOT(interop, 6, HDCFN)(interop, (void *)0x1234, &face));
    say("bad dc out", face == NULL);
    from_dc(interop, dc, "Segoe UI", 400, 0);
    from_dc(interop, dc, "Verdana", 400, 0);
    from_dc(interop, dc, "MS Gothic", 400, 0);
    from_dc(interop, dc, "MS Gothic", 550, 0);
    from_dc(interop, dc, "MS Gothic", 600, 0);
    from_dc(interop, dc, "MS Gothic", 400, 1);
    from_dc(interop, dc, "MS Gothic", 900, 1);
    from_dc(interop, dc, "MS PGothic", 700, 0);
    from_dc(interop, dc, "MS UI Gothic", 400, 0);
    from_dc(interop, dc, "MS Sans Serif", 400, 0);
    from_dc(interop, dc, "System", 400, 0);
    say("release interop", SLOT(interop, 2, REFFN)(interop));
    say("factory", refs(factory));
    put("dwhdc: done\r\n");
    ExitProcess(42);
}
