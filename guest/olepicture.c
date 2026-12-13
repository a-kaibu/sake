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
#include "out.h"
#include "paint.h"
#include "input.h"

typedef struct {
    DWORD data1;
    WORD data2;
    WORD data3;
    BYTE data4[8];
} GUID;

typedef struct Unknown Unknown;
typedef struct {
    LONG(WINAPI *query_interface)(Unknown *self, const GUID *iid, void **out);
    DWORD(WINAPI *add_ref)(Unknown *self);
    DWORD(WINAPI *release)(Unknown *self);
} UnknownVtbl;
struct Unknown {
    const UnknownVtbl *vtbl;
};

typedef struct Picture Picture;
typedef struct {
    LONG(WINAPI *query_interface)(Picture *self, const GUID *iid, void **out);
    DWORD(WINAPI *add_ref)(Picture *self);
    DWORD(WINAPI *release)(Picture *self);
    LONG(WINAPI *get_handle)(Picture *self, DWORD *handle);
    LONG(WINAPI *get_hpal)(Picture *self, DWORD *palette);
    LONG(WINAPI *get_type)(Picture *self, SHORT *type);
    LONG(WINAPI *get_width)(Picture *self, LONG *width);
    LONG(WINAPI *get_height)(Picture *self, LONG *height);
    LONG(WINAPI *render)(Picture *self, HDC dc, LONG x, LONG y, LONG cx, LONG cy, LONG src_x, LONG src_y, LONG src_cx, LONG src_cy, const RECT *bounds);
} PictureVtbl;
struct Picture {
    const PictureVtbl *vtbl;
};

typedef void *HGLOBAL;
typedef void *HRSRC;
IMPORT HRSRC WINAPI FindResourceA(HINSTANCE module, LPCSTR name, LPCSTR type);
IMPORT HGLOBAL WINAPI LoadResource(HINSTANCE module, HRSRC resource);
IMPORT LPVOID WINAPI LockResource(HGLOBAL data);
IMPORT DWORD WINAPI SizeofResource(HINSTANCE module, HRSRC resource);
IMPORT HGLOBAL WINAPI GlobalAlloc(UINT flags, DWORD bytes);
IMPORT LPVOID WINAPI GlobalLock(HGLOBAL memory);
IMPORT BOOL WINAPI GlobalUnlock(HGLOBAL memory);
IMPORT UINT WINAPI GlobalFlags(HGLOBAL memory);
IMPORT int WINAPI MulDiv(int number, int numerator, int denominator);
IMPORT int WINAPI GetDeviceCaps(HDC dc, int index);
IMPORT LONG WINAPI CoInitialize(void *reserved);
IMPORT LONG WINAPI CreateStreamOnHGlobal(HGLOBAL memory, BOOL release, Unknown **stream);
IMPORT LONG WINAPI OleLoadPicture(Unknown *stream, LONG size, BOOL run_mode, const GUID *iid, void **out);

#define GMEM_MOVEABLE 0x0002u
#define LOGPIXELSX 88
#define LOGPIXELSY 90
#define RT_RCDATA ((LPCSTR)10)

static const GUID IID_IPicture = {0x7BF80980u, 0xBF32u, 0x101Au, {0x8B, 0xBB, 0x00, 0xAA, 0x00, 0x30, 0x0C, 0xAB}};

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_byte(BYTE value) {
    static const char digits[] = "0123456789abcdef";
    char text[3];
    text[0] = digits[value >> 4];
    text[1] = digits[value & 15];
    text[2] = 0;
    put(text);
}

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
    /* IStream::Read — 小さいブロックの流れを読む (位置の進み・端までの切り詰め・数の書き出し) */
    {
        HGLOBAL memory;
        Unknown *stream;
        void **vt;
        LONG(WINAPI *read_fn)(Unknown *, void *, DWORD, DWORD *);
        BYTE *bytes;
        char buffer[8];
        DWORD got;
        memory = GlobalAlloc(0x42, 6);
        bytes = (BYTE *)GlobalLock(memory);
        bytes[0] = 0x11; bytes[1] = 0x22; bytes[2] = 0x33; bytes[3] = 0x44; bytes[4] = 0x55; bytes[5] = 0x66;
        GlobalUnlock(memory);
        put_value("streamread.create", (DWORD)CreateStreamOnHGlobal(memory, TRUE, &stream));
        put("\r\n");
        vt = *(void ***)stream;
        read_fn = (LONG(WINAPI *)(Unknown *, void *, DWORD, DWORD *))vt[3];
        buffer[0] = 0; buffer[1] = 0; buffer[2] = 0; buffer[3] = 0;
        got = 0;
        put_value("streamread.first", (DWORD)read_fn(stream, buffer, 2, &got));
        put("\r\n");
        put_value("streamread.got1", got);
        put("\r\n");
        put_value("streamread.bytes1", (DWORD)(BYTE)buffer[0] | ((DWORD)(BYTE)buffer[1] << 8));
        put("\r\n");
        put_value("streamread.rest", (DWORD)read_fn(stream, buffer, 8, &got));
        put("\r\n");
        put_value("streamread.got2", got);
        put("\r\n");
        put_value("streamread.bytes2", (DWORD)(BYTE)buffer[0] | ((DWORD)(BYTE)buffer[1] << 8) | ((DWORD)(BYTE)buffer[2] << 16) | ((DWORD)(BYTE)buffer[3] << 24));
        put("\r\n");
        put_value("streamread.end", (DWORD)read_fn(stream, buffer, 1, &got));
        put("\r\n");
        put_value("streamread.got3", got);
        put("\r\n");
        put_value("streamread.release", stream->vtbl->release(stream));
        put("\r\n");
    }
    ReleaseDC(NULL, screen);
    put("olepicture: end\r\n");
    ExitProcess(42);
}
