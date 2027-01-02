/*
 * 矩形と領域を渡す Present、裏の面と大きさの違うクライアント領域への Present の縦断シナリオ (d3d9)。DISCARD と COPY の装置で、
 * 窓を一色で出してから、模様を塗った裏の面を矩形や領域を渡して出し、答えと窓の全ての画素のハッシュと幾つかの点の色を書く。
 */
#include "d3d9target.h"
#include "input.h"

#define SWAP_DISCARD 1u
#define SWAP_COPY 3u

/* 四つの色の区画と、中央の細い縞を持つ模様を裏の面に塗る。 */
static void pattern(DWORD w, DWORD h) {
    static const DWORD COLORS[4] = {0xFF802000u, 0xFF00C040u, 0xFF0040E0u, 0xFFF0F0F0u};
    RECT part;
    DWORD i;
    for (i = 0; i < 4; i++) {
        part.left = (int)((i & 1) * w / 2);
        part.top = (int)((i >> 1) * h / 2);
        part.right = part.left + (int)(w / 2);
        part.bottom = part.top + (int)(h / 2);
        SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 1, (DWORD)&part, 1, COLORS[i], 0x3F800000u, 0);
    }
    for (i = 0; i < w; i += 3) {
        part.left = (int)i;
        part.top = (int)(h / 2) - 2;
        part.right = (int)i + 1;
        part.bottom = (int)(h / 2) + 2;
        SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 1, (DWORD)&part, 1, 0xFF000000u | (i * 4), 0x3F800000u, 0);
    }
}

/* 背景でない画素を囲む矩形 (左、上、右、下)。無ければ全て 0。 */
static void covered(const DWORD *pixels) {
    DWORD box[4] = {64, 48, 0, 0};
    DWORD x, y;
    for (y = 0; y < 48; y++) {
        for (x = 0; x < 64; x++) {
            if (pixels[y * 64 + x] != 0x00101010u) {
                box[0] = x < box[0] ? x : box[0];
                box[1] = y < box[1] ? y : box[1];
                box[2] = x + 1 > box[2] ? x + 1 : box[2];
                box[3] = y + 1 > box[3] ? y + 1 : box[3];
            }
        }
    }
    if (box[2] == 0) {
        box[0] = 0;
        box[1] = 0;
    }
    d3d_words("covered", 0, box, 4);
}

/* 一行と一列の全ての画素。 */
static void stripes(const DWORD *pixels) {
    DWORD column[48];
    DWORD y;
    for (y = 0; y < 48; y++) {
        column[y] = pixels[y * 64 + 20];
    }
    d3d_words("row", 0, pixels + 20 * 64, 64);
    d3d_words("column", 0, column, 48);
}

static int is_named(const char *name, const char *wanted) {
    while (*name != 0 && *name == *wanted) {
        name++;
        wanted++;
    }
    return *name == *wanted;
}

static void window_pixels(const char *name, DWORD w) {
    static DWORD pixels[64 * 48];
    static const int AT[5][2] = {{0, 0}, {5, 5}, {33, 11}, {45, 35}, {63, 47}};
    HDC dc = GetDC(window);
    DWORD hash = 2166136261u;
    int x, y;
    DWORD i;
    for (y = 0; y < 48; y++) {
        for (x = 0; x < 64; x++) {
            pixels[y * 64 + x] = GetPixel(dc, x, y);
            hash = (hash ^ pixels[y * 64 + x]) * 16777619u;
        }
    }
    line("hash", hash);
    for (i = 0; i < 5; i++) {
        line("pixel", GetPixel(dc, AT[i][0], AT[i][1]));
    }
    ReleaseDC(window, dc);
    covered(pixels);
    if (is_named(name, "source wide") || is_named(name, "both out") || is_named(name, "both under") || is_named(name, "past row")) {
        stripes(pixels);
    }
    /* 100×30 の裏の面の、両方の軸が縮んで切り落とす矩形は全ての行を書く。 */
    if (w == 100 && is_named(name, "source wide")) {
        int row;
        for (row = 0; row < 48; row++) {
            d3d_words("line", 0, pixels + row * 64, 64);
        }
    }
}

typedef struct {
    DWORD size, type, count, bytes;
    RECT bound;
    RECT parts[2];
} REGION;

static void present(const char *name, DWORD w, DWORD h, const RECT *source, const RECT *dest, const REGION *region) {
    DWORD hr;
    put(name);
    put("\r\n");
    SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 1, 0xFF101010u, 0x3F800000u, 0);
    SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, 0, 0, 0, 0);
    pattern(w, h);
    SetLastError(1234);
    hr = SLOT(CALL4, dev, DEVICE9_PRESENT)(dev, (DWORD)source, (DWORD)dest, 0, (DWORD)region);
    line("present", hr);
    line("error", GetLastError());
    window_pixels(name, w);
}

static void device(DWORD swap, DWORD w, DWORD h) {
    static const RECT cut = {8, 8, 40, 24}, place = {4, 4, 36, 28}, small = {30, 10, 46, 22}, same = {8, 8, 24, 20};
    static const RECT over = {50, 40, 80, 60}, away = {40, 30, 90, 80}, under = {-8, -8, 24, 16}, empty = {10, 10, 10, 20};
    static const RECT turned = {20, 20, 10, 10}, outside = {100, 100, 120, 120};
    /* 端の切り落としが割り切れない矩形と、両方が外へ出る矩形。 */
    static const RECT left = {-7, -5, 24, 16}, wide = {-7, -5, 70, 55}, far = {-3, 0, 13, 48}, big = {-5, -7, 70, 60};
    /* 窓の始めと裏の面の終わりで切り、強く縮めるので、残った窓の区間を戻すと裏の面を越える矩形。 */
    static const RECT deep = {0, -10, 100, 90}, dot = {-1, -1, 2, 2}, tall = {0, -10, 64, 90}, strip = {0, -1, 64, 2};
    static const RECT broad = {0, 0, 90, 70}, patch = {-5, -5, 13, 9};
    static const REGION none = {32, 1, 0, 0, {0, 0, 0, 0}, {{0, 0, 0, 0}, {0, 0, 0, 0}}};
    static const REGION spill = {32, 1, 1, 16, {-10, -10, 200, 12}, {{-10, -10, 200, 12}, {0, 0, 0, 0}}};
    static const REGION one = {32, 1, 1, 16, {2, 2, 20, 20}, {{2, 2, 20, 20}, {0, 0, 0, 0}}};
    static const REGION two = {32, 1, 2, 32, {0, 0, 60, 44}, {{0, 0, 8, 8}, {50, 36, 60, 44}}};
    DWORD words[14];
    d3d_fill(words, 14, 0);
    words[0] = w;
    words[1] = h;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[6] = swap;
    words[7] = (DWORD)window;
    words[8] = 1;
    words[13] = 0x80000000u;
    line("swap", swap);
    line("width", w);
    line("device", SLOT(CALL6, d3d, D3D9_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x50, (DWORD)words, (DWORD)&dev));
    if (dev == NULL) {
        ExitProcess(1);
    }
    present("all", w, h, NULL, NULL, NULL);
    present("source cut", w, h, &cut, NULL, NULL);
    present("dest place", w, h, NULL, &place, NULL);
    present("same size", w, h, &same, &small, NULL);
    present("shrunk", w, h, &cut, &small, NULL);
    present("grown", w, h, &same, &place, NULL);
    present("source over", w, h, &over, NULL, NULL);
    present("dest away", w, h, NULL, &away, NULL);
    present("source under", w, h, &under, NULL, NULL);
    present("dest under", w, h, NULL, &under, NULL);
    present("source empty", w, h, &empty, NULL, NULL);
    present("dest empty", w, h, NULL, &empty, NULL);
    present("source turned", w, h, &turned, NULL, NULL);
    present("dest turned", w, h, NULL, &turned, NULL);
    present("source outside", w, h, &outside, NULL, NULL);
    present("dest outside", w, h, NULL, &outside, NULL);
    present("one region", w, h, NULL, NULL, &one);
    present("two regions", w, h, NULL, NULL, &two);
    present("source left", w, h, &left, NULL, NULL);
    present("dest left", w, h, NULL, &left, NULL);
    present("source wide", w, h, &wide, NULL, NULL);
    present("dest wide", w, h, NULL, &wide, NULL);
    present("both out", w, h, &over, &away, NULL);
    present("both under", w, h, &far, &big, NULL);
    present("no region", w, h, NULL, NULL, &none);
    present("spilled region", w, h, NULL, NULL, &spill);
    present("region cut", w, h, &cut, NULL, &one);
    present("region place", w, h, NULL, &place, &one);
    present("region moved", w, h, &same, &small, &one);
    present("past dot", w, h, &deep, &dot, NULL);
    present("past row", w, h, &tall, &strip, NULL);
    present("past patch", w, h, &broad, &patch, NULL);
    d3d_release("dev.release", dev);
    dev = NULL;
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeD3d9present"};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9present: start\r\n");
    wc.instance = instance;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeD3d9present", "d3d9", 0x80000000u, 0, 0, 64, 48, NULL, NULL, instance, NULL);
    ShowWindow(window, SW_SHOWNORMAL);
    d3d = Direct3DCreate9(32);
    device(SWAP_COPY, 64, 48);
    device(SWAP_DISCARD, 64, 48);
    device(SWAP_COPY, 32, 24);
    device(SWAP_DISCARD, 100, 30);
    d3d_release("d3d.release", d3d);
    put("d3d9present: end\r\n");
    ExitProcess(42);
}
