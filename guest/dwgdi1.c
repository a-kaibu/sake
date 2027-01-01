/*
 * IDWriteGdiInterop1 の CreateFontFromLOGFONT と GetFontSignature。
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


typedef HRESULT(WINAPI *QUERYFN)(void *self, const GUID *iid, void **got);
typedef DWORD(WINAPI *NUMBERFN)(void *self);
typedef HRESULT(WINAPI *SIGNFN)(void *self, void *object, void *signature);
typedef HRESULT(WINAPI *FROMLOG1)(void *self, const void *logfont, void *collection, void **got);

static const GUID IID_INTEROP1 = {0x4556be70, 0x3abd, 0x4f70, {0x90, 0xbe, 0x42, 0x17, 0x80, 0xa6, 0xf5, 0x15}};

static void signature_of(const char *what, void *one, DWORD slot, void *object) {
    unsigned char signature[24];
    DWORD i;
    for (i = 0; i < sizeof signature; i++) {
        signature[i] = 0xaa;
    }
    SetLastError(1234);
    say(what, (DWORD)SLOT(one, slot, SIGNFN)(one, object, signature));
    add("signature=");
    for (i = 0; i < sizeof signature; i++) {
        add_hex(signature[i], 2);
    }
    flush();
    say("error", GetLastError());
}

static void chosen(void *one, const char *name, DWORD weight, DWORD italic, void *within) {
    static LOGFONT log;
    void *font = (void *)MARK, *face = NULL;
    HRESULT hr;
    log = log_of(name, weight);
    log.italic = (unsigned char)italic;
    SetLastError(1234);
    hr = SLOT(one, 8, FROMLOG1)(one, &log, within, &font);
    add("from ");
    add(name);
    add_field(" ", weight);
    add_field(" ", italic);
    add_field(" own=", within != NULL);
    add_field(" hr=", (DWORD)hr);
    flush();
    say("error", GetLastError());
    say("null", font == NULL);
    if (hr != 0) {
        return;
    }
    say("font refs", refs(font));
    say("weight", SLOT(font, 4, NUMBERFN)(font));
    say("simulations", SLOT(font, 10, NUMBERFN)(font));
    say("factory", refs(factory));
    say("collection", refs(collection));
    signature_of("sign font", one, 10, font);
    SLOT(font, 13, MADE1)(font, &face);
    signature_of("sign face", one, 9, face);
    release(face);
    release(font);
    say("factory after", refs(factory));
    say("collection after", refs(collection));
}

void entry(void) {
    void *interop = NULL, *one = NULL, *font = (void *)MARK;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwgdi1");
    SLOT(factory, 17, INTEROPFN)(factory, &interop);
    say("qi interop1", (DWORD)SLOT(interop, 0, QUERYFN)(interop, &IID_INTEROP1, &one));
    say("same", one == interop);
    say("factory", refs(factory));
    say("collection", refs(collection));
    chosen(one, "Segoe UI", 400, 0, NULL);
    chosen(one, "Segoe UI", 400, 0, collection);
    chosen(one, "MS Gothic", 700, 1, NULL);
    chosen(one, "MS PGothic", 400, 0, collection);
    chosen(one, "Verdana", 400, 0, NULL);
    chosen(one, "No Such Face", 400, 0, NULL);
    chosen(one, "No Such Face", 400, 0, collection);
    SetLastError(1234);
    say("null logfont", (DWORD)SLOT(one, 8, FROMLOG1)(one, NULL, NULL, &font));
    say("null", font == NULL);
    say("error", GetLastError());
    signature_of("sign null face", one, 9, NULL);
    signature_of("sign null font", one, 10, NULL);
    release(one);
    say("release interop", SLOT(interop, 2, REFFN)(interop));
    say("factory", refs(factory));
    put("dwgdi1: done\r\n");
    ExitProcess(42);
}
