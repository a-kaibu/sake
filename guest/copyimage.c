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

static DWORD pixels[16];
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

/* 縮め・広げの重みを読む: 幅 from・高さ 1 の画素 (青は奇数の列だけ 255、緑は左から右へ 0〜255、赤は左端だけ 255) を幅 to に写す。 */
static void weights(int from, int to, int tall) {
    HBITMAP source, made;
    int i, x;
    for (x = 0; x < from; x++) {
        pixels[x] = (DWORD)(x & 1) * 255u + (DWORD)(x * 255 / (from - 1)) * 0x100u + (x == 0 ? 0xFF0000u : 0u);
    }
    source = tall ? CreateBitmap(1, from, 1, 32, pixels) : CreateBitmap(from, 1, 1, 32, pixels);
    made = (HBITMAP)CopyImage(source, 0, tall ? 1 : to, tall ? to : 1, 0);
    line("from", (DWORD)from);
    line("to", (DWORD)to);
    line("tall", (DWORD)tall);
    GetBitmapBits(made, sizeof(read), read);
    for (i = 0; i < to; i++) {
        line(" w", read[i]);
    }
    DeleteObject((HGDIOBJ)made);
    DeleteObject((HGDIOBJ)source);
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
    {
        static const int FROMS[6] = {2, 3, 4, 5, 8, 12};
        static const int TOS[12] = {1, 2, 3, 4, 5, 6, 7, 9, 13, 16, 25, 40};
        for (s = 0; s < 6; s++) {
            for (f = 0; f < 12; f++) {
                weights(FROMS[s], TOS[f], 0);
            }
        }
        for (f = 0; f < 12; f++) {
            weights(4, TOS[f], 1);
        }
    }
    put("copyimage: end\r\n");
    ExitProcess(42);
}
