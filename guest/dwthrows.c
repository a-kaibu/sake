/*
 * 失敗を投げる仕組みを通る DirectWrite の失敗。仕組みを初めて使うと最後のエラーが 0 になるので、場合ごとに dwrite.dll を読み込み直して見る。
 *
 * - <場合>: 答えと、呼んだ後の最後のエラー (0x1234 のままなら仕組みを通らない)、続けて知らない種類の工場を作った後の最後のエラー
 *   (0 なら読み込み直しで仕組みが初めに戻っている)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"
#include "dwsource.h"

IMPORT void *WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(void *module);
IMPORT void *WINAPI GetProcAddress(void *module, LPCSTR name);
typedef HRESULT(WINAPI *CREATEFN)(DWORD type, const GUID *iid, void **got);
typedef HRESULT(WINAPI *RANGEDFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *NAMEDFN)(void *self, const WCHAR *name, DWORD start, DWORD length);
typedef HRESULT(WINAPI *SPACEDFN)(void *self, DWORD leading, DWORD trailing, DWORD least, DWORD start, DWORD length);
typedef HRESULT(WINAPI *NAMEATFN)(void *self, DWORD position, WCHAR *name, DWORD room, DWORD *range);
typedef HRESULT(WINAPI *DRAWFN)(void *self, void *context, void *renderer, DWORD x, DWORD y);

static CREATEFN create;
static void *format, *layout;
static const WCHAR TEXT[] = {'a', 'b', 'c'};
static const WCHAR WRONG[] = {'!', '!', 0};

static HRESULT gdi(DWORD ppd, void **got) { return SLOT(factory, 19, GDILAYOUTFN)(factory, TEXT, 3, format, F_ONE, F_ONE, ppd, NULL, 0, got); }
static HRESULT mapping(void *from, DWORD weight) {
    DWORD covered = 0, scale = 0;
    void *fallback = NULL, *font = NULL;
    HRESULT hr;
    source_text = TEXT;
    source_length = 3;
    source_locale = ENGLISH;
    SLOT(factory, 26, OUTFN)(factory, &fallback);
    SetLastError(MARK);
    hr = SLOT(fallback, 3, MAPFN)(fallback, from, 0, 3, NULL, NULL, weight, 0, 5, &covered, &font, &scale);
    if (font != NULL) {
        release(font);
    }
    return hr;
}
static HRESULT unscaled(DWORD slot) {
    static DWORD found[64];
    DWORD count = 0;
    void *made_layout = NULL;
    HRESULT hr;
    gdi(0, &made_layout);
    SetLastError(MARK);
    hr = slot == 60 ? SLOT(made_layout, 60, OUTFN)(made_layout, found) : SLOT(made_layout, slot, ITEMSFN)(made_layout, found, 8, &count);
    return hr;
}
static HRESULT run(DWORD number) {
    void *got = NULL;
    DWORD range[2], count = 0;
    switch (number) {
    case 0: return 0;
    case 1: return SLOT(layout, 32, RANGEDFN)(layout, 0, 0, 1);
    case 2: return SLOT(layout, 32, RANGEDFN)(layout, 400, 1, 0xFFFFFFFFu);
    case 3: return SLOT(layout, 33, RANGEDFN)(layout, 3, 0, 1);
    case 4: return SLOT(layout, 34, RANGEDFN)(layout, 0, 0, 1);
    case 5: return SLOT(layout, 35, RANGEDFN)(layout, 0, 0, 1);
    case 6: return SLOT(layout, 36, RANGEDFN)(layout, 1, 1, 0xFFFFFFFFu);
    case 7: return SLOT(layout, 28, SETFN)(layout, F_NEG_ONE);
    case 8: return SLOT(layout, 29, SETFN)(layout, F_NEG_ONE);
    case 9: return SLOT(layout, 31, NAMEDFN)(layout, NULL, 0, 1);
    case 10: return SLOT(layout, 31, NAMEDFN)(layout, GOTHIC, 1, 0xFFFFFFFFu);
    case 11: return SLOT(layout, 41, NAMEDFN)(layout, NULL, 0, 1);
    case 12: return SLOT(layout, 41, NAMEDFN)(layout, WRONG, 0, 1);
    case 13: return SLOT(layout, 41, NAMEDFN)(layout, ENGLISH, 1, 0xFFFFFFFFu);
    case 14: return SLOT(layout, 46, NAMEATFN)(layout, 0, text, 2, range);
    case 15: return SLOT(layout, 57, NAMEATFN)(layout, 0, text, 2, range);
    case 16: return SLOT(layout, 69, SPACEDFN)(layout, F_NAN, 0, 0, 0, 1);
    case 17: return SLOT(layout, 69, SPACEDFN)(layout, 0, 0, F_NEG_ONE, 0, 1);
    case 18: return SLOT(layout, 69, SPACEDFN)(layout, 0, 0, 0, 1, 0xFFFFFFFFu);
    case 19: return SLOT(factory, 18, LAYOUTFN)(factory, NULL, 1, format, F_ONE, F_ONE, &got);
    case 20: return SLOT(factory, 18, LAYOUTFN)(factory, TEXT, 1, NULL, F_ONE, F_ONE, &got);
    case 21: return SLOT(factory, 18, LAYOUTFN)(factory, TEXT, 1, format, F_NEG_ONE, F_ONE, &got);
    case 22: return SLOT(factory, 18, LAYOUTFN)(factory, TEXT, 1, format, F_ONE, F_NAN, &got);
    case 23: return gdi(F_NAN, &got);
    case 24: return unscaled(60);
    case 25: return unscaled(59);
    case 26: return unscaled(62);
    case 27: return mapping((void *)&source, 0);
    case 28: return mapping((void *)&source, 1000);
    case 29: return mapping(NULL, 400);
    case 30: return mapping((void *)&source, 400);
    case 31: return SLOT(factory, 18, LAYOUTFN)(factory, TEXT, 3, format, F_ONE, F_ONE, &got);
    case 32: return SLOT(layout, 60, OUTFN)(layout, items);
    case 33: return SLOT(layout, 62, ITEMSFN)(layout, items, 1, &count);
    case 34: return SLOT(layout, 59, ITEMSFN)(layout, items, 0, &count);
    case 35: return SLOT(layout, 58, DRAWFN)(layout, NULL, NULL, 0, 0);
    default: return SLOT(factory, 20, TWOFN)(factory, NULL, &got);
    }
}
static DWORD current;
static HRESULT outcome;
static void body(void) {
    SetLastError(MARK);
    outcome = run(current);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwthrows: start\r\n");
    for (current = 0; current < 37; current++) {
        void *module = LoadLibraryA("dwrite.dll");
        void *got = NULL;
        DWORD error;
        create = (CREATEFN)GetProcAddress(module, "DWriteCreateFactory");
        create(1, &IID_FACTORY, &factory);
        format = gothic(0x41800000u);
        SLOT(factory, 18, LAYOUTFN)(factory, TEXT, 3, format, F_ONE, F_ONE, &layout);
        outcome = (HRESULT)MARK;
        guarded("raised", body);
        error = GetLastError();
        add_number(current);
        row[at] = 0;
        put(row);
        at = 0;
        put(" ");
        put_hex((DWORD)outcome);
        put(" ");
        put_hex(error);
        SetLastError(MARK);
        create(7, &IID_FACTORY, &got);
        line(" then", GetLastError());
        release(layout);
        release(format);
        release(factory);
        FreeLibrary(module);
    }
    put("dwthrows: done\r\n");
    ExitProcess(42);
}
