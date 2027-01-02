/*
 * IDWriteGdiInterop::CreateFontFaceFromHdc: 家族に本物の太字か斜体がある書体を、太さと斜体を変えて DC に選んだときの実体。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *INTEROPFN)(void *self, void **got);
typedef DWORD(WINAPI *REFFN)(void *self);

typedef struct {
    long height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike, charset, out, clip, quality, pitch;
    WCHAR face[32];
} LOGFONT;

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

static void from_dc(void *interop, void *dc, const char *name, DWORD weight, DWORD italic) {
    static LOGFONT log;
    void *face = NULL, *made;
    HRESULT hr;
    log = log_of(name, weight);
    log.italic = (unsigned char)italic;
    log.charset = 1;
    made = CreateFontIndirectW(&log);
    SelectObject(dc, made);
    hr = SLOT(interop, 6, HDCFN)(interop, dc, &face);
    add(name);
    add_field(" ", weight);
    add_field(" ", italic);
    add_field(" hr=", (DWORD)hr);
    if (hr == 0) {
        add_field(" simulations=", SLOT(face, 6, NUMBERFN)(face));
        add_field(" weight=", SLOT(face, 37, NUMBERFN)(face));
        add_field(" style=", SLOT(face, 39, NUMBERFN)(face));
        add_field(" glyphs=", SLOT(face, 9, NUMBERFN)(face) & 0xffffu);
        release(face);
    }
    flush();
}

void entry(void) {
    static const char *const families[] = {"Segoe UI", "Verdana", "Segoe UI Light", "Segoe UI Semilight", "Segoe UI Semibold", "Segoe UI Black"};
    static const DWORD weights[] = {100, 400, 450, 451, 500, 501, 549, 550, 551, 600, 608, 609, 611, 612, 700, 750, 751, 900};
    void *interop = NULL;
    void *dc;
    DWORD family, weight, italic;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwhdcb");
    SLOT(factory, 17, INTEROPFN)(factory, &interop);
    dc = CreateCompatibleDC(NULL);
    for (family = 0; family < sizeof(families) / sizeof(families[0]); family++) {
        for (italic = 0; italic < 2; italic++) {
            for (weight = 0; weight < sizeof(weights) / sizeof(weights[0]); weight++) {
                from_dc(interop, dc, families[family], weights[weight], italic);
            }
        }
    }
    release(interop);
    put("dwhdcb: done\r\n");
    ExitProcess(42);
}
