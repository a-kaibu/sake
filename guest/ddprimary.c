/*
 * いろいろな形式の面から、クリッパのウィンドウの付いた主面への転送。ウィンドウの画素を読む。
 *
 * 転送元が A4R4G4B4 か 8 ビットの色表の、キー付きの転送は測らない (ddkeyed.c と同じ理由)。
 * システムメモリの R8G8B8 からの転送も測らない: 808 の Windows では DDERR_EXCEPTION (転送の中の例外) になる。
 */
#include "ddpix.h"
#include "gdi.h"
#include "paint.h"

IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

typedef HRESULT(WINAPI *MAKE_PALETTE)(void *self, DWORD flags, const DWORD *entries, void **made, void *outer);

#define ROWS 9
#define COLUMNS 5
#define CELL_WIDTH 32
#define CELL_HEIGHT 8

struct effect {
    const char *name;
    DWORD width;
    DWORD flags;
    DWORD mirror;
};

static const struct form FORMS[ROWS - 1] = {IS_RGB565, IS_RGB555, IS_A1RGB5, IS_RGB32, IS_ARGB32, IS_A4RGB4, IS_PAL8, IS_PAL8};
static const struct effect EFFECTS[COLUMNS] = {
    {"same", 16, 0, 0}, {"grow", 25, 0, 0}, {"shrink", 9, 0, 0}, {"mirror", 16, 0x800, 2}, {"key", 16, 0x10000, 0},
};
/* 色表の最後の行は、色表を付けた面。 */
#define PAINTED 7
#define SAFE_KEYS 5

static HRESULT answers[ROWS][COLUMNS];
static DWORD fx[25];
static DWORD entries[256];

static DWORD numbered(DWORD i) {
    return i * 0x01234567u + 0x00a5c3e1u;
}

static void send(void *front, void *source, DWORD row, DWORD column, const struct form *form) {
    const struct effect *effect = &EFFECTS[column];
    DWORD ends[8] = {0, 0, 0, 0, 0, 0, 16, 2};
    DWORD i;
    ends[0] = 40 + column * CELL_WIDTH;
    ends[1] = 40 + row * CELL_HEIGHT;
    ends[2] = ends[0] + effect->width;
    ends[3] = ends[1] + 2;
    for (i = 0; i < 25; i++) {
        fx[i] = 0;
    }
    fx[0] = 100;
    fx[1] = effect->mirror;
    fx[23] = fx[24] = numbered(3) & (form->format[2] == 16 ? 0xffffu : 0xffffffffu);
    answers[row][column] = ((BLT)SLOT(front, 5))(front, ends, source, ends + 4, BLT_WAIT | effect->flags, fx);
}

static void row_of(void *front, DWORD place, DWORD row, void *palette) {
    const struct form *form = &FORMS[row];
    DWORD bytes = form->format[2] / 8;
    void *source = made(form, PLAIN | place, 16, 2);
    BYTE *pixels;
    DWORD i;
    if (row == PAINTED) {
        ((CALL2)SLOT(source, 31))(source, palette);
    }
    pixels = open_pixels(source);
    for (i = 0; i < 32; i++) {
        store(pixels + i / 16 * got[4] + i % 16 * bytes, bytes, numbered(i));
    }
    close_pixels(source);
    for (i = 0; i < COLUMNS; i++) {
        if ((EFFECTS[i].flags & 0x10000) == 0 || row < SAFE_KEYS) {
            send(front, source, row, i, form);
        }
    }
    release(source);
}

static DWORD pixel(HWND window, DWORD x, DWORD y) {
    HDC dc = GetDC(window);
    DWORD color = GetPixel(dc, (int)x, (int)y);
    ReleaseDC(window, dc);
    return color;
}

static void answered(void) {
    DWORD row;
    DWORD column;
    for (row = 0; row < ROWS - 1; row++) {
        put(FORMS[row].name);
        for (column = 0; column < COLUMNS; column++) {
            word("hr", (DWORD)answers[row][column]);
        }
        put("\r\n");
    }
}

/* 最後の行は、塗った色が見えたことで転送が画面へ出たと分かる印。 */
static void settle(HWND window, void *front, DWORD color) {
    DWORD ends[4] = {40, 40 + (ROWS - 1) * CELL_HEIGHT, 42, 42 + (ROWS - 1) * CELL_HEIGHT};
    DWORD filled;
    DWORD i;
    for (i = 0; i < 25; i++) {
        fx[i] = 0;
    }
    fx[0] = 100;
    fx[20] = color;
    filled = (DWORD)((BLT)SLOT(front, 5))(front, ends, NULL, NULL, BLT_WAIT | 0x400, fx);
    for (i = 0; pixel(window, 0, (ROWS - 1) * CELL_HEIGHT) != (color & 0xff) * 0x010101u; i++) {
        if (i == 100) {
            /* CI の仮想機の表示では、途中の転送で主面が失われる (DDERR_SURFACELOST)。画素は読めないので、転送の答えだけを書く。 */
            put("hidden");
            word("fill", filled);
            put("\r\n");
            answered();
            ExitProcess(42);
        }
        Sleep(50);
    }
}

static void place_of(HWND window, void *front, DWORD place, void *palette) {
    DWORD ends[4] = {40, 40, 40 + COLUMNS * CELL_WIDTH, 40 + ROWS * CELL_HEIGHT};
    DWORD row;
    DWORD column;
    DWORD i;
    for (i = 0; i < 25; i++) {
        fx[i] = 0;
    }
    fx[0] = 100;
    fx[20] = 0x00123456u;
    ((BLT)SLOT(front, 5))(front, ends, NULL, NULL, BLT_WAIT | 0x400, fx);
    for (row = 0; row < ROWS - 1; row++) {
        row_of(front, place, row, palette);
    }
    settle(window, front, place == VIDEO ? 0x00777777u : 0x00333333u);
    for (row = 0; row < ROWS - 1; row++) {
        for (column = 0; column < COLUMNS; column++) {
            if ((EFFECTS[column].flags & 0x10000) != 0 && row >= SAFE_KEYS) {
                continue;
            }
            put(FORMS[row].name);
            put(row == PAINTED ? " painted " : " ");
            put(EFFECTS[column].name);
            word("place", place);
            word("hr", (DWORD)answers[row][column]);
            for (i = 0; i <= EFFECTS[column].width; i++) {
                DWORD color = pixel(window, column * CELL_WIDTH + i, row * CELL_HEIGHT + 1);
                put(" ");
                digits(color & 0xff);
                digits(color >> 8 & 0xff);
                digits(color >> 16 & 0xff);
            }
            put("\r\n");
        }
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static HWND shown(void) {
    WNDCLASSA wc = {0, proc, 0, 0, GetModuleHandleA(NULL), NULL, NULL, NULL, NULL, "SakeDdprimary"};
    HWND window;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDdprimary", "ddprimary", 0x80000000u, 40, 40, COLUMNS * CELL_WIDTH, ROWS * CELL_HEIGHT, NULL, NULL, wc.instance, NULL);
    ShowWindow(window, 5);
    return window;
}

void entry(void) {
    HWND window;
    struct wanted wanted = {HAS_CAPS, 0, 0, 0, {0x200, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *clipper = NULL;
    void *palette = NULL;
    void *front;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddprimary: start\r\n");
    open_all(EX);
    window = shown();
    word("primary", (DWORD)make(0, &wanted, &front));
    word("clipper", (DWORD)((CALL4)SLOT(dd[0], 4))(dd[0], NULL, &clipper, NULL));
    for (i = 0; i < 256; i++) {
        entries[i] = (i * 0x010305u) & 0xffffffu;
    }
    word("palette", (DWORD)((MAKE_PALETTE)SLOT(dd[0], 5))(dd[0], 0x44, entries, &palette, NULL));
    put("\r\n");
    ((CALL3)SLOT(clipper, 8))(clipper, NULL, window);
    ((CALL2)SLOT(front, 28))(front, clipper);
    place_of(window, front, SYSTEM, palette);
    place_of(window, front, VIDEO, palette);
    release(front);
    release(clipper);
    release(palette);
    DestroyWindow(window);
    end_all();
    put("ddprimary: exit\r\n");
    ExitProcess(42);
}
