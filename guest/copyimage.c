/*
 * CopyImage でビットマップを写す (user32)。写しの大きさ・画素の形・画素を読み、指定ごとの違いと誤りを見る。
 */
#include "paint.h"
#include "out.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HANDLE WINAPI CopyImage(HANDLE image, UINT type, int cx, int cy, UINT flags);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bpp, const void *bits);
IMPORT LONG WINAPI GetBitmapBits(HBITMAP bitmap, LONG count, void *bits);

#define MARK 1234u

static DWORD pixels[12];
static DWORD read[256];

static HBITMAP device_bitmap(void) {
    DWORD i;
    for (i = 0; i < 12; i++) {
        pixels[i] = 0x00100000u * (i + 1) + 0x00000300u * i + i * 17u;
    }
    return CreateBitmap(4, 3, 1, 32, pixels);
}

static HBITMAP mono_bitmap(void) {
    static const BYTE bits[6] = {0xA0, 0, 0x50, 0, 0xF0, 0};
    return CreateBitmap(4, 3, 1, 1, bits);
}

static HBITMAP section(void) {
    BITMAPINFOHEADER header = {sizeof(BITMAPINFOHEADER), 4, 3, 1, 32, BI_RGB, 0, 0, 0, 0, 0};
    DWORD *made = NULL;
    HBITMAP bitmap = CreateDIBSection(NULL, &header, DIB_RGB_COLORS, (LPVOID *)&made, NULL, 0);
    DWORD i;
    for (i = 0; i < 12; i++) {
        made[i] = 0x00010000u * (i + 1) * 20u + 0x00000100u * i + 200u - i * 11u;
    }
    return bitmap;
}

static void describe(HANDLE bitmap) {
    BITMAP info = {0};
    LONG length, i;
    DWORD size = (DWORD)GetObjectA((HGDIOBJ)bitmap, sizeof(info), &info);
    line(" size", size);
    if (size == 0) {
        return;
    }
    line(" width", (DWORD)info.width);
    line(" height", (DWORD)info.height);
    line(" stride", (DWORD)info.width_bytes);
    line(" bits", info.bits_pixel);
    line(" section", info.bits != NULL);
    for (i = 0; i < 256; i++) {
        read[i] = 0;
    }
    length = GetBitmapBits((HBITMAP)bitmap, sizeof(read), read);
    line(" length", (DWORD)length);
    for (i = 0; i < (length + 3) / 4; i++) {
        line(" pixel", read[i]);
    }
}

static void copy(const char *name, HANDLE source, UINT type, int cx, int cy, UINT flags) {
    HANDLE made;
    DWORD error;
    SetLastError(MARK);
    made = CopyImage(source, type, cx, cy, flags);
    error = GetLastError();
    put(name);
    put("\r\n");
    line(" made", made != NULL);
    line(" same", made == source);
    line(" error", error);
    if (made != NULL) {
        describe(made);
    }
}

void entry(void) {
    static const int SIZES[6][2] = {{0, 0}, {4, 3}, {8, 6}, {2, 2}, {5, 0}, {0, 5}};
    static const UINT FLAGS[5] = {0, 0x0004u, 0x2000u, 0x0001u, 0x2004u};
    HBITMAP sources[3];
    DWORD s, f, i;
    GetSystemMetrics(0);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("copyimage: start\r\n");
    sources[0] = device_bitmap();
    sources[1] = section();
    sources[2] = mono_bitmap();
    for (s = 0; s < 3; s++) {
        line("source", s);
        describe(sources[s]);
        for (f = 0; f < 5; f++) {
            for (i = 0; i < 6; i++) {
                line("flags", FLAGS[f]);
                line("cx", (DWORD)SIZES[i][0]);
                line("cy", (DWORD)SIZES[i][1]);
                copy("copy", sources[s], 0, SIZES[i][0], SIZES[i][1], FLAGS[f]);
            }
        }
    }
    {
        HBITMAP doomed = device_bitmap();
        copy("delete", doomed, 0, 0, 0, 0x0008u);
        describe(doomed);
        doomed = device_bitmap();
        copy("delete.resized", doomed, 0, 2, 2, 0x0008u);
        describe(doomed);
        doomed = device_bitmap();
        copy("delete.org", doomed, 0, 0, 0, 0x000Cu);
        describe(doomed);
    }
    copy("null", NULL, 0, 0, 0, 0);
    copy("stray", (HANDLE)0x1234, 0, 0, 0, 0);
    copy("type", sources[0], 3, 0, 0, 0);
    copy("negative.cx", sources[0], 0, -2, 0, 0);
    copy("negative.cy", sources[0], 0, 0, -2, 0);
    put("copyimage: end\r\n");
    ExitProcess(42);
}
