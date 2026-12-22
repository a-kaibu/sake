/*
 * BMP を OleLoadPicture で読む縦断シナリオ (ole32 の CreateStreamOnHGlobal、oleaut32 の OleLoadPicture と IPicture)。
 * 体験版 4907 (FVP) は 24 ビットの BMP (ファイルの終わりに 1 バイト余る) を GlobalAlloc の塊に読み、
 * OleLoadPicture(流れ, 塊の大きさ, TRUE, IID_IPicture) で読んで get_Handle のビットマップを使い、DeleteObject で消してから
 * 絵を Release する。
 *
 * 形 (ビットの数、上下、幅の端数、余り、ヘッダーの大きさの欄) と、大きさの引数と fRunmode の組ごとに、答え・絵の大きさ・
 * GetObjectA の答え・ビットマップの記憶の初めの行・画素を書く。続けて、消したビットマップの絵の Release を測る。
 */
#include "olepicture.h"

typedef struct {
    const char *name;
    LONG width, height;
    WORD bits;
    /* ファイルの終わりに足すバイト数。 */
    DWORD tail;
    /* ヘッダーに書くファイルの大きさから引く数。 */
    DWORD lie;
    /* 1 メートルの画素の数。 */
    LONG density;
    /* lSize に渡す、塊の大きさからの差。ALL なら 0 を渡す。 */
    LONG size;
    BOOL run_mode;
    /* ヘッダーに書く画素の大きさ (biSizeImage)。 */
    DWORD image;
} CASE;
#define ALL 0x7FFFFFFF

static const CASE CASES[] = {
    {"plain", 5, 3, 24, 0, 0, 0, ALL, FALSE, 0},
    {"run", 5, 3, 24, 0, 0, 0, ALL, TRUE, 0},
    {"sized", 5, 3, 24, 0, 0, 0, 0, TRUE, 0},
    {"trailing", 5, 3, 24, 1, 0, 0, 0, TRUE, 0},
    {"trial", 8, 6, 24, 1, 1, 2834, 0, TRUE, 0},
    {"density", 8, 6, 24, 0, 0, 11811, 0, TRUE, 0},
    {"wide", 97, 2, 24, 0, 0, 0, 0, TRUE, 0},
    {"down", 5, -3, 24, 0, 0, 0, 0, TRUE, 0},
    {"deep", 5, 3, 32, 0, 0, 0, 0, TRUE, 0},
    {"image", 5, 3, 24, 0, 0, 0, 0, TRUE, 48},
    {"image.short", 5, 3, 24, 0, 0, 0, 0, TRUE, 7},
};

static void put16(BYTE *at, DWORD value) {
    at[0] = (BYTE)value;
    at[1] = (BYTE)(value >> 8);
}

static void put32(BYTE *at, DWORD value) {
    put16(at, value);
    put16(at + 2, value >> 16);
}

/* 場合 `c` の BMP を塊に書く。 */
static HGLOBAL file_of(const CASE *c, DWORD *size) {
    DWORD rows = (DWORD)(c->height < 0 ? -c->height : c->height);
    DWORD pitch = ((DWORD)c->width * c->bits / 8 + 3) & ~3u;
    HGLOBAL memory;
    BYTE *to;
    DWORD i;
    *size = 54 + pitch * rows + c->tail;
    memory = GlobalAlloc(GMEM_MOVEABLE, *size);
    to = (BYTE *)GlobalLock(memory);
    for (i = 0; i < *size; i++) {
        to[i] = i < 54 ? 0 : (BYTE)(i * 37 + (i >> 3));
    }
    to[0] = 'B';
    to[1] = 'M';
    put32(to + 2, *size - c->lie);
    put32(to + 10, 54);
    put32(to + 14, 40);
    put32(to + 18, (DWORD)c->width);
    put32(to + 22, (DWORD)c->height);
    put16(to + 26, 1);
    put16(to + 28, c->bits);
    put32(to + 34, c->image);
    put32(to + 38, (DWORD)c->density);
    put32(to + 42, (DWORD)c->density);
    GlobalUnlock(memory);
    return memory;
}

/* 絵の画素を 24 ビットの DIB へ描いて、上の行から書く。 */
static void render(Picture *picture, HDC screen, LONG hm_width, LONG hm_height, int width, int height) {
    BITMAPINFO256 info;
    BYTE *bits = NULL;
    HBITMAP dib;
    HDC dc;
    HGDIOBJ old;
    int x, y;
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
    put_value("  render", (DWORD)picture->vtbl->render(picture, dc, 0, 0, width, height, 0, hm_height, hm_width, -hm_height, NULL));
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
}

static void show(const CASE *c, HDC screen) {
    DWORD size;
    HGLOBAL memory = file_of(c, &size);
    Unknown *stream = NULL;
    Picture *picture = NULL;
    LONG hm_width = 0, hm_height = 0, hr;
    SHORT type = 0;
    DWORD handle = 0;
    BITMAP bitmap;
    LONG i;
    put(c->name);
    put("\r\n");
    CreateStreamOnHGlobal(memory, TRUE, &stream);
    SetLastError(1234);
    hr = OleLoadPicture(stream, c->size == ALL ? 0 : (LONG)size + c->size, c->run_mode, &IID_IPicture, (void **)&picture);
    put_value("  load", (DWORD)hr);
    put_value(" error", GetLastError());
    put_value(" picture", picture != NULL);
    put_value(" global.flags", GlobalFlags(memory));
    put("\r\n");
    if (hr == 0) {
        put_value("  type.hr", (DWORD)picture->vtbl->get_type(picture, &type));
        put_value(" type", (DWORD)type);
        picture->vtbl->get_width(picture, &hm_width);
        picture->vtbl->get_height(picture, &hm_height);
        put_value(" width", (DWORD)hm_width);
        put_value(" height", (DWORD)hm_height);
        put_value(" handle.hr", (DWORD)picture->vtbl->get_handle(picture, &handle));
        put("\r\n");
        put_value("  object", (DWORD)GetObjectA((HGDIOBJ)handle, sizeof bitmap, &bitmap));
        put_value(" bm.type", (DWORD)bitmap.type);
        put_value(" bm.width", (DWORD)bitmap.width);
        put_value(" bm.height", (DWORD)bitmap.height);
        put_value(" bm.width_bytes", (DWORD)bitmap.width_bytes);
        put_value(" bm.planes", bitmap.planes);
        put_value(" bm.bits_pixel", bitmap.bits_pixel);
        put_value(" bm.bits", bitmap.bits != NULL);
        put("\r\n");
        put("  bits ");
        for (i = 0; i < bitmap.width_bytes && i < 24; i++) {
            put_byte(((const BYTE *)bitmap.bits)[i]);
        }
        put("\r\n");
        render(picture, screen, hm_width, hm_height, bitmap.width, bitmap.height);
        put_value("  picture.release", picture->vtbl->release(picture));
        put_value(" object", (DWORD)GetObjectA((HGDIOBJ)handle, sizeof bitmap, &bitmap));
        put("\r\n");
    }
    put_value("  stream.release", stream->vtbl->release(stream));
    put("\r\n");
}

/* 絵のビットマップを消してから絵を放す。 */
static void deleted(void) {
    DWORD size;
    HGLOBAL memory = file_of(&CASES[2], &size);
    Unknown *stream = NULL;
    Picture *picture = NULL;
    DWORD handle = 0;
    BITMAP bitmap;
    put("deleted\r\n");
    CreateStreamOnHGlobal(memory, TRUE, &stream);
    put_value("  load", (DWORD)OleLoadPicture(stream, (LONG)size, TRUE, &IID_IPicture, (void **)&picture));
    stream->vtbl->release(stream);
    picture->vtbl->get_handle(picture, &handle);
    put_value(" delete", (DWORD)DeleteObject((HGDIOBJ)handle));
    put_value(" object", (DWORD)GetObjectA((HGDIOBJ)handle, sizeof bitmap, &bitmap));
    put("\r\n");
    SetLastError(1234);
    put_value("  picture.release", picture->vtbl->release(picture));
    put_value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    HDC screen;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("olebmp: start\r\n");
    CoInitialize(NULL);
    screen = GetDC(NULL);
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        show(&CASES[i], screen);
    }
    deleted();
    ReleaseDC(NULL, screen);
    put("olebmp: end\r\n");
    ExitProcess(42);
}
