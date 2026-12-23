/*
 * windowscodecs.dll の CMYK の変換の測定: 変換器の初期化と写しの後の最後のエラー、CMYK の源の大きさの変換とパレット、三色と CMYK の
 * 間の値。
 */
#include "wic.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *CONVERT)(const GUID *, void *, void **);

#define COLORS 256u

static void *wic;
static DWORD seed;
static DWORD pixels[COLORS], got[COLORS * 2];

static DWORD next(void) {
    seed = seed * 214013u + 2531011u;
    return seed >> 16;
}

static void *made(DWORD slot) {
    void *object = NULL;
    CALL1(wic, slot, &object);
    return object;
}

static void *bitmap(DWORD w, DWORD h, DWORD format, DWORD stride) {
    void *object = NULL;
    CALL7(wic, NEW_BITMAP_MEMORY, w, h, &formats[format].guid, stride, stride * h, pixels, &object);
    SetLastError(MARK);
    return object;
}

static void copy(void *source, DWORD w, DWORD h, DWORD format) {
    DWORD stride = (w * formats[format].bits + 7) / 8;
    fill(got, 0xcc, sizeof got);
    show("    copy", CALL4(source, COPY_PIXELS, NULL, stride, stride * h, got));
    bytes("     is", got, stride * h);
    SetLastError(MARK);
}

static void convert(DWORD from, DWORD to, DWORD dither, DWORD kind) {
    void *source = bitmap(16, 2, from, 128), *converter = made(NEW_CONVERTER);
    HRESULT hr;
    put("convert ");
    put(formats[from].name);
    put(" ");
    put(formats[to].name);
    put("\r\n");
    SetLastError(MARK);
    hr = CALL7(converter, INITIALIZE, source, &formats[to].guid, dither, NULL, 0, 0, kind);
    if (show("  hr", hr) == 0) {
        copy(converter, 16, 2, to);
        copy(converter, 16, 2, to);
    }
    RELEASE(converter);
    RELEASE(source);
    SetLastError(MARK);
}

static void flat(void *source, DWORD to) {
    CONVERT convert = (CONVERT)GetProcAddress(LoadLibraryA("windowscodecs.dll"), "WICConvertBitmapSource");
    void *made = NULL;
    HRESULT hr;
    put("flat ");
    put(formats[to].name);
    put("\r\n");
    SetLastError(MARK);
    hr = convert(&formats[to].guid, source, &made);
    if (show("  hr", hr) == 0) {
        copy(made, 16, 4, to);
        RELEASE(made);
    }
    SetLastError(MARK);
}

void entry(void) {
    void *source, *scaler, *palette;
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    seed = 11;
    for (i = 0; i < COLORS; i++) {
        DWORD low = next(), high = next();
        pixels[i] = low | high << 16;
    }
    SetLastError(MARK);
    source = bitmap(16, 4, F_BGRA, 64);
    palette = bitmap(16, 4, F_CMYK, 64);
    flat(source, F_BGR24);
    flat(palette, F_CMYK);
    flat(source, F_BGR24);
    flat(palette, F_BGRA);
    flat(source, F_BGR24);
    flat(palette, F_CMYK);
    flat(source, F_BGRA);
    flat(source, F_BGR24);
    RELEASE(source);
    RELEASE(palette);
    SetLastError(MARK);
    for (k = 0; k < 2; k++) {
        convert(F_CMYK, F_BGRA, 0, 0);
        convert(F_BGRA, F_CMYK, 0, 0);
    }
    for (k = 0; k < FORMATS; k++) {
        convert(F_CMYK, k, 0, 7);
        if (k < FIRST_INDEXED) {
            convert(k, F_CMYK, 0, 0);
        }
    }
    convert(F_CMYK, F_IDX8, 8, 7);
    convert(F_CMYK, F_IDX8, 1, 7);
    convert(F_CMYK, F_IDX8, 0, 1);
    convert(F_CMYK, F_IDX8, 0, 0);
    convert(F_CMYK, F_BGR565, 1, 0);
    convert(F_CMYK, F_BGRA, 99, 0);
    convert(F_CMYK, F_BGRA, 0, 99);
    convert(F_CMYK, F_CMYK, 99, 99);
    convert(F_BGRA, F_CMYK, 99, 0);
    convert(F_BGRA, F_CMYK, 0, 99);
    convert(F_CMYK, F_GRAY8, 99, 0);
    convert(F_CMYK, F_BGR565, 99, 0);
    convert(F_CMYK, F_BGR565, 0, 99);
    convert(F_CMYK, F_BW, 99, 0);
    convert(F_CMYK, F_BW, 1, 0);
    convert(F_CMYK, F_IDX8, 99, 7);
    convert(F_CMYK, F_IDX8, 0, 99);
    convert(F_CMYK, F_IDX8, 0, 13);
    source = bitmap(16, 4, F_CMYK, 64);
    flat(source, F_BGRA);
    flat(source, F_IDX8);
    flat(source, F_CMYK);
    for (k = 0; k < 5; k++) {
        scaler = made(NEW_SCALER);
        line("scale", k);
        show("  hr", CALL4(scaler, INITIALIZE, source, 9, 3, k));
        SetLastError(MARK);
        describe("  scaled", scaler);
        SetLastError(MARK);
        copy(scaler, 9, 3, F_BGRA);
        RELEASE(scaler);
        SetLastError(MARK);
    }
    palette = made(NEW_PALETTE);
    SetLastError(MARK);
    for (k = 0; k < 2; k++) {
        show("palette", CALL3(palette, PALETTE_BITMAP, source, 16, 0));
        SetLastError(MARK);
    }
    RELEASE(palette);
    RELEASE(source);
    ExitProcess(42);
}
