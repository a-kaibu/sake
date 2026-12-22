/*
 * msvfw32 の DrawDibOpen・DrawDibDraw・DrawDibClose。体験版 9ecfad46086a (吉里吉里2) は遅延読み込みの msvfw32 で画面へ DIB を写す。
 *
 * 32 ビットの DIB の面を選んだメモリ DC へ、点ごとに違う色の 8x6 の DIB を写し、面の各点が元のどの点の色かを文字で書く (元の点は
 * 左上から A-Z・a-v、背景は '.'、どれでもない色は '?')。等倍・一部・-1 の大きさ・拡大・縮小・上から下への並び・続きに置いた画素・
 * 旗・原点をずらした DC・切り抜きと、NULL の引数の答え、DC の伸縮のモードと最後のエラー (前に 1234) が残るかを見る。
 */
#include "out.h"
#include "gdi.h"

typedef HANDLE HDRAWDIB;
IMPORT HDRAWDIB WINAPI DrawDibOpen(void);
IMPORT BOOL WINAPI DrawDibClose(HDRAWDIB dib);
IMPORT BOOL WINAPI DrawDibDraw(HDRAWDIB dib, HDC dc, int x, int y, int width, int height, const void *header, const void *bits, int xs, int ys, int swidth, int sheight, UINT flags);
IMPORT int WINAPI GetStretchBltMode(HDC dc);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);
IMPORT BOOL WINAPI SetViewportOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT int WINAPI IntersectClipRect(HDC dc, int left, int top, int right, int bottom);
IMPORT int WINAPI SelectClipRgn(HDC dc, HRGN region);

#define MARK 1234u
#define WIDTH 18
#define HEIGHT 13
#define SW 8
#define SH 6
#define GROUND 0x00808080u

static DWORD *surface;
static HDC dc;
static HDRAWDIB dib;
/* 写す前に DC に決める伸縮のモード。 */
static int before = 1;

/* 見出しと、その続きの画素。 */
static struct {
    BITMAPINFOHEADER header;
    DWORD pixels[SW * SH];
} image, down;

static DWORD color(int x, int y) {
    int at = y * SW + x;
    return (DWORD)(((at * 5 + 3) << 16) | ((at * 3 + 7) << 8) | (at + 1));
}

static char letter(DWORD pixel) {
    int x, y;
    pixel &= 0xffffffu;
    if (pixel == GROUND) {
        return '.';
    }
    for (y = 0; y < SH; y++) {
        for (x = 0; x < SW; x++) {
            if (color(x, y) == pixel) {
                int at = y * SW + x;
                return (char)(at < 26 ? 'A' + at : 'a' + at - 26);
            }
        }
    }
    return '?';
}

static void clear(void) {
    int i;
    GdiFlush();
    for (i = 0; i < WIDTH * HEIGHT; i++) {
        surface[i] = GROUND;
    }
}

static void show(void) {
    int x, y;
    GdiFlush();
    for (y = 0; y < HEIGHT; y++) {
        char row[WIDTH + 1];
        int seen = 0;
        for (x = 0; x < WIDTH; x++) {
            row[x] = letter(surface[y * WIDTH + x]);
            seen |= row[x] != '.';
        }
        row[WIDTH] = 0;
        if (seen) {
            line("  row", (DWORD)y);
            put("    ");
            put(row);
            put("\r\n");
        }
    }
}

typedef struct {
    int x, y, width, height, xs, ys, swidth, sheight;
} PLACE;

static void draw(const char *name, HDRAWDIB handle, HDC target, const PLACE *at, const void *header, const void *bits, UINT flags) {
    BOOL result;
    DWORD error;
    clear();
    SetStretchBltMode(dc, before);
    SetLastError(MARK);
    result = DrawDibDraw(handle, target, at->x, at->y, at->width, at->height, header, bits, at->xs, at->ys, at->swidth, at->sheight, flags);
    error = GetLastError();
    line(name, (DWORD)result);
    line("  after", error);
    line("  mode", (DWORD)GetStretchBltMode(dc));
    show();
}

static void head(BITMAPINFOHEADER *header, int height) {
    header->size = sizeof(*header);
    header->width = SW;
    header->height = height;
    header->planes = 1;
    header->bit_count = 32;
}

void entry(void) {
    static const PLACE same = {2, 3, SW, SH, 0, 0, SW, SH};
    static const PLACE part = {1, 2, 4, 3, 2, 1, 4, 3};
    static const PLACE own_size = {2, 3, -1, -1, 0, 0, SW, SH};
    static const PLACE whole = {2, 3, SW, SH, 0, 0, -1, -1};
    static const PLACE twice = {1, 0, SW * 2, SH * 2, 0, 0, SW, SH};
    static const PLACE half = {1, 1, SW / 2, SH / 2, 0, 0, SW, SH};
    static const PLACE uneven = {0, 0, 13, 11, 1, 1, 5, 4};
    static const PLACE aside = {-4, 3, 13, 11, 1, 1, 5, 4};
    static const PLACE outside = {-3, -2, SW, SH, 0, 0, SW, SH};
    static const PLACE beyond = {2, 3, SW, SH, 4, 3, SW, SH};
    static const PLACE nothing = {2, 3, 0, 0, 0, 0, SW, SH};
    HDRAWDIB second;
    static BITMAPINFO256 info;
    HBITMAP bitmap;
    int x, y;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("drawdib: start\r\n");
    info.header.size = sizeof(info.header);
    info.header.width = WIDTH;
    info.header.height = -HEIGHT;
    info.header.planes = 1;
    info.header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    bitmap = CreateDIBSection(dc, &info, 0, (void **)&surface, NULL, 0);
    SelectObject(dc, bitmap);
    head(&image.header, SH);
    head(&down.header, -SH);
    for (y = 0; y < SH; y++) {
        for (x = 0; x < SW; x++) {
            image.pixels[(SH - 1 - y) * SW + x] = color(x, y);
            down.pixels[y * SW + x] = color(x, y);
        }
    }
    line("mode.first", (DWORD)GetStretchBltMode(dc));
    SetLastError(MARK);
    dib = DrawDibOpen();
    line("open.after", GetLastError());
    line("open", dib != NULL);
    SetLastError(MARK);
    second = DrawDibOpen();
    line("open.second.after", GetLastError());
    line("open.second", second != NULL && second != dib);
    draw("same", dib, dc, &same, &image.header, image.pixels, 0);
    draw("same.again", dib, dc, &same, &image.header, image.pixels, 0);
    draw("same.following", dib, dc, &same, &image.header, NULL, 0);
    draw("same.part", dib, dc, &part, &image.header, image.pixels, 0);
    draw("same.own", dib, dc, &own_size, &image.header, image.pixels, 0);
    draw("same.whole", dib, dc, &whole, &image.header, image.pixels, 0);
    draw("same.outside", dib, dc, &outside, &image.header, image.pixels, 0);
    draw("same.beyond", dib, dc, &beyond, &image.header, image.pixels, 0);
    draw("same.nothing", dib, dc, &nothing, &image.header, image.pixels, 0);
    draw("down", dib, dc, &same, &down.header, down.pixels, 0);
    draw("down.part", dib, dc, &part, &down.header, down.pixels, 0);
    draw("twice", dib, dc, &twice, &image.header, image.pixels, 0);
    draw("half", dib, dc, &half, &image.header, image.pixels, 0);
    draw("uneven", dib, dc, &uneven, &image.header, image.pixels, 0);
    draw("uneven.outside", dib, dc, &aside, &image.header, image.pixels, 0);
    draw("uneven.down", dib, dc, &uneven, &down.header, down.pixels, 0);
    before = 4;
    draw("halftone.half", dib, dc, &half, &image.header, image.pixels, 0);
    draw("halftone.same", dib, dc, &same, &image.header, image.pixels, 0);
    before = 1;
    draw("flag.same_draw", dib, dc, &same, &image.header, image.pixels, 0x8);
    draw("flag.same_hdc", dib, dc, &same, &image.header, image.pixels, 0x4);
    draw("flag.just_draw", dib, dc, &same, &image.header, image.pixels, 0x80);
    draw("flag.dont_draw", dib, dc, &same, &image.header, image.pixels, 0x10);
    draw("flag.not_key", dib, dc, &same, &image.header, image.pixels, 0x800);
    SetViewportOrgEx(dc, 3, 2, NULL);
    draw("origin", dib, dc, &same, &image.header, image.pixels, 0);
    SetViewportOrgEx(dc, 0, 0, NULL);
    IntersectClipRect(dc, 4, 4, 9, 8);
    draw("clip", dib, dc, &same, &image.header, image.pixels, 0);
    SelectClipRgn(dc, NULL);
    draw("other.handle", second, dc, &same, &image.header, image.pixels, 0);
    draw("null.handle", NULL, dc, &same, &image.header, image.pixels, 0);
    draw("null.dc", dib, NULL, &same, &image.header, image.pixels, 0);
    draw("null.header", dib, dc, &same, NULL, image.pixels, 0);
    SetLastError(MARK);
    line("close", (DWORD)DrawDibClose(dib));
    line("close.after", GetLastError());
    line("close.second", (DWORD)DrawDibClose(second));
    line("close.null", (DWORD)DrawDibClose(NULL));
    line("close.null.after", GetLastError());
    put("drawdib: exit\r\n");
    ExitProcess(42);
}
