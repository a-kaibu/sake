/*
 * JPEG を OleLoadPicture で読む縦断シナリオ (ole32 の CreateStreamOnHGlobal、oleaut32 の OleLoadPicture と IPicture)。
 * NScripter の体験版は arc.nsa の JPEG (baseline、4:2:0) を GlobalAlloc の塊に読み、CreateStreamOnHGlobal(塊, TRUE) と
 * OleLoadPicture(流れ, 0, FALSE, IID_IPicture) で IPicture にし、get_Width・get_Height (HIMETRIC) を
 * MulDiv(.., GetDeviceCaps(LOGPIXELSX), 2540) で画素にして、24 ビットの DIB を選んだ DC へ
 * Render(dc, 0, 0, 幅, 高さ, 0, 高さ (HIMETRIC), 幅 (HIMETRIC), -高さ (HIMETRIC), NULL) で描く。
 *
 * 資源 (guest/olepicture.rc) の JPEG ごとに同じ順で呼び、次を書く:
 * - CreateStreamOnHGlobal と OleLoadPicture の HRESULT と後の最後のエラー。
 * - get_Type、get_Width・get_Height、get_Handle のビットマップの GetObjectA (型・幅・高さ・行のバイト数・面・画素のビット数・
 *   ビットの有無)。
 * - 画素の幅と高さ、Render の HRESULT と、24 ビットの DIB (上から下) の全ての画素 (行ごとに B G R の 16 進)。
 * - Release の答え (流れと絵)。
 * 続けて GRAD と NOISE を NScripter と同じ順と引数で読み、描く (flipped)。
 */
#include "olepicture.h"

static void show(const char *name, HINSTANCE module, HDC screen) {
    HRSRC found = FindResourceA(module, name, RT_RCDATA);
    DWORD size = SizeofResource(module, found);
    const BYTE *source = (const BYTE *)LockResource(LoadResource(module, found));
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, size);
    BYTE *target = (BYTE *)GlobalLock(memory);
    Unknown *stream = NULL;
    Picture *picture = NULL;
    LONG hr;
    SHORT type = 0;
    LONG hm_width = 0;
    LONG hm_height = 0;
    DWORD handle = 0;
    BITMAP bitmap;
    int width;
    int height;
    BITMAPINFO256 info;
    BYTE *bits = NULL;
    HBITMAP dib;
    HDC dc;
    HGDIOBJ old;
    DWORD i;
    int x;
    int y;
    for (i = 0; i < size; i++) {
        target[i] = source[i];
    }
    GlobalUnlock(memory);
    put(name);
    put("\r\n");
    SetLastError(1234);
    hr = CreateStreamOnHGlobal(memory, TRUE, &stream);
    put_value("  stream", (DWORD)hr);
    put_value(" error", GetLastError());
    put_value(" global.flags", GlobalFlags(memory));
    put("\r\n");
    SetLastError(1234);
    hr = OleLoadPicture(stream, 0, FALSE, &IID_IPicture, (void **)&picture);
    put_value("  load", (DWORD)hr);
    put_value(" error", GetLastError());
    put_value(" global.flags", GlobalFlags(memory));
    put("\r\n");
    if (hr < 0) {
        put_value("  stream.release", stream->vtbl->release(stream));
        put("\r\n");
        return;
    }
    SetLastError(1234);
    hr = picture->vtbl->get_type(picture, &type);
    put_value("  type.hr", (DWORD)hr);
    put_value(" type", (DWORD)type);
    put_value(" error", GetLastError());
    SetLastError(1234);
    hr = picture->vtbl->get_width(picture, &hm_width);
    put_value(" width.hr", (DWORD)hr);
    put_value(" width", (DWORD)hm_width);
    put_value(" error", GetLastError());
    SetLastError(1234);
    hr = picture->vtbl->get_height(picture, &hm_height);
    put_value(" height.hr", (DWORD)hr);
    put_value(" height", (DWORD)hm_height);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(1234);
    hr = picture->vtbl->get_handle(picture, &handle);
    put_value("  handle.hr", (DWORD)hr);
    put_value(" error", GetLastError());
    put_value(" object", (DWORD)GetObjectA((HGDIOBJ)handle, sizeof bitmap, &bitmap));
    put_value(" bm.type", (DWORD)bitmap.type);
    put_value(" bm.width", (DWORD)bitmap.width);
    put_value(" bm.height", (DWORD)bitmap.height);
    put_value(" bm.width_bytes", (DWORD)bitmap.width_bytes);
    put_value(" bm.planes", bitmap.planes);
    put_value(" bm.bits_pixel", bitmap.bits_pixel);
    put_value(" bm.bits", bitmap.bits != NULL);
    put("\r\n");
    put("  first memory row ");
    for (x = 0; x < bitmap.width * 3; x++) {
        put_byte(((const BYTE *)bitmap.bits)[x]);
    }
    put("\r\n");
    width = MulDiv(hm_width, GetDeviceCaps(screen, LOGPIXELSX), 2540);
    height = MulDiv(hm_height, GetDeviceCaps(screen, LOGPIXELSY), 2540);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = 24;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    dib = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, (LPVOID *)&bits, NULL, 0);
    dc = CreateCompatibleDC(screen);
    old = SelectObject(dc, dib);
    put_value("  pixels.width", (DWORD)width);
    put_value(" pixels.height", (DWORD)height);
    SetLastError(1234);
    put_value(" render", (DWORD)picture->vtbl->render(picture, dc, 0, 0, width, height, 0, hm_height, hm_width, -hm_height, NULL));
    put_value(" error", GetLastError());
    put("\r\n");
    GdiFlush();
    for (y = 0; y < height; y++) {
        put("  row ");
        for (x = 0; x < width * 3; x++) {
            put_byte(bits[y * ((width * 3 + 3) & ~3) + x]);
        }
        put("\r\n");
    }
    SelectObject(dc, old);
    DeleteDC(dc);
    DeleteObject(dib);
    SetLastError(1234);
    put_value("  picture.release", picture->vtbl->release(picture));
    put_value(" error", GetLastError());
    SetLastError(1234);
    put_value(" stream.release", stream->vtbl->release(stream));
    put_value(" error", GetLastError());
    put("\r\n");
}

/* NScripter の順: 流れを OleLoadPicture のすぐ後に放し、下から上の 24 ビットの DIB へ
 * Render(dc, 0, 高さ, 幅, -高さ, 0, 0, 幅 (HIMETRIC), 高さ (HIMETRIC), NULL) で描く。 */
static void flipped(const char *name, HINSTANCE module, HDC screen) {
    HRSRC found = FindResourceA(module, name, RT_RCDATA);
    DWORD size = SizeofResource(module, found);
    const BYTE *source = (const BYTE *)LockResource(LoadResource(module, found));
    HGLOBAL memory = GlobalAlloc(GMEM_MOVEABLE, size);
    BYTE *target = (BYTE *)GlobalLock(memory);
    Unknown *stream = NULL;
    Picture *picture = NULL;
    LONG hm_width = 0;
    LONG hm_height = 0;
    int width;
    int height;
    BITMAPINFO256 info;
    BYTE *bits = NULL;
    HBITMAP dib;
    HDC dc;
    HGDIOBJ old;
    DWORD i;
    int x;
    int y;
    for (i = 0; i < size; i++) {
        target[i] = source[i];
    }
    GlobalUnlock(memory);
    put(name);
    put(" flipped\r\n");
    put_value("  stream", (DWORD)CreateStreamOnHGlobal(memory, TRUE, &stream));
    put_value(" load", (DWORD)OleLoadPicture(stream, 0, FALSE, &IID_IPicture, (void **)&picture));
    put_value(" stream.release", stream->vtbl->release(stream));
    put("\r\n");
    picture->vtbl->get_width(picture, &hm_width);
    picture->vtbl->get_height(picture, &hm_height);
    width = MulDiv(hm_width, GetDeviceCaps(screen, LOGPIXELSX), 2540);
    height = MulDiv(hm_height, GetDeviceCaps(screen, LOGPIXELSY), 2540);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = 24;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    dib = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, (LPVOID *)&bits, NULL, 0);
    dc = CreateCompatibleDC(NULL);
    old = SelectObject(dc, dib);
    SetLastError(1234);
    put_value("  render", (DWORD)picture->vtbl->render(picture, dc, 0, height, width, -height, 0, 0, hm_width, hm_height, NULL));
    put_value(" error", GetLastError());
    put("\r\n");
    GdiFlush();
    for (y = 0; y < height; y++) {
        put("  memory row ");
        for (x = 0; x < width * 3; x++) {
            put_byte(bits[y * ((width * 3 + 3) & ~3) + x]);
        }
        put("\r\n");
    }
    SelectObject(dc, old);
    DeleteDC(dc);
    DeleteObject(dib);
    put_value("  picture.release", picture->vtbl->release(picture));
    put("\r\n");
}

void entry(void) {
    HINSTANCE module;
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("olepicture: start\r\n");
    put_value("coinit", (DWORD)CoInitialize(NULL));
    put("\r\n");
    module = GetModuleHandleA(NULL);
    screen = GetDC(NULL);
    show("GRAD", module, screen);
    show("NOISE", module, screen);
    show("BARS", module, screen);
    show("N444", module, screen);
    show("G422", module, screen);
    show("RST", module, screen);
    show("GRAY", module, screen);
    flipped("GRAD", module, screen);
    flipped("NOISE", module, screen);
    ReleaseDC(NULL, screen);
    put("olepicture: end\r\n");
    ExitProcess(42);
}
