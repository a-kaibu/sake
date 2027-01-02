/*
 * 互換層の中で時間を使う呼び出しを繰り返すゲスト。描画 (BitBlt) も小さな API も命令をほとんど実行しないので、
 * 命令の数だけで時刻を進める互換層では QueryPerformanceCounter が繰り返しの間ずっと同じになる。
 * 行: <場合>=<0 か 1>。時刻の値は実行ごとに変わるので書かない。
 */
#include "out.h"
#include "gdi.h"

IMPORT DWORD WINAPI GetFileType(HANDLE file);
IMPORT BOOL WINAPI QueryPerformanceCounter(unsigned long long *count);

#define SIDE 256
#define BLITS 64
#define CALLS 2000

static HDC made(void) {
    BITMAPINFOHEADER header;
    LPVOID bits;
    HDC dc = CreateCompatibleDC(NULL);
    header.size = sizeof header;
    header.width = SIDE;
    header.height = -SIDE;
    header.planes = 1;
    header.bit_count = 32;
    header.compression = BI_RGB;
    header.size_image = 0;
    header.x_per_meter = 0;
    header.y_per_meter = 0;
    header.clr_used = 0;
    header.clr_important = 0;
    SelectObject(dc, CreateDIBSection(dc, &header, DIB_RGB_COLORS, &bits, NULL, 0));
    return dc;
}

static unsigned long long counter(void) {
    unsigned long long now = 0;
    QueryPerformanceCounter(&now);
    return now;
}

void entry(void) {
    HDC source;
    HDC target;
    unsigned long long before;
    int still = 0;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source = made();
    target = made();

    /* 大きな転送は一回ごとに数える。 */
    before = counter();
    for (i = 0; i < BLITS; i++) {
        unsigned long long after;
        BitBlt(target, 0, 0, SIDE, SIDE, source, 0, 0, SRCCOPY);
        after = counter();
        if (after == before) {
            still++;
        }
        before = after;
    }
    put("every_blit_moves_the_counter=");
    put_hex(still == 0);
    put("\r\n");

    /* 小さな呼び出しは繰り返しの全体で数える。 */
    before = counter();
    for (i = 0; i < CALLS; i++) {
        GetFileType(out);
    }
    put("calls_move_the_counter=");
    put_hex(counter() != before);
    put("\r\n");
    ExitProcess(42);
}
