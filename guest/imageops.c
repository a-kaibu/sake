/*
 * comctl32 の画像の並びを作り、足し、消し、描く関数 (ImageList_Create・ImageList_Add・ImageList_ReplaceIcon・
 * ImageList_Remove・ImageList_SetBkColor・ImageList_SetIconSize・ImageList_Draw・ImageList_DrawEx) を問うゲスト。
 * 流れから読む側は guest/imagelist.c。
 *
 * 画像は 4x3。色のビットマップの画素は番号と位置で決まる値、マスクは市松。帯は ImageList_GetImageInfo のビットマップを
 * GetObjectA と GetDIBits で書き、描いた結果は 32 ビットの DIB セクションの画素で書く。
 */
#include "out.h"
#include "gdi.h"
#include "rows.h"

typedef struct {
    HBITMAP image;
    HBITMAP mask;
    int unused1;
    int unused2;
    RECT rect;
} IMAGEINFO;
typedef struct {
    BOOL icon;
    DWORD x;
    DWORD y;
    HBITMAP mask;
    HBITMAP color;
} ICONINFO;

IMPORT HANDLE WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);
IMPORT BOOL WINAPI ImageList_Destroy(HANDLE list);
IMPORT int WINAPI ImageList_Add(HANDLE list, HBITMAP image, HBITMAP mask);
IMPORT int WINAPI ImageList_ReplaceIcon(HANDLE list, int index, HICON icon);
IMPORT BOOL WINAPI ImageList_Remove(HANDLE list, int index);
IMPORT COLORREF WINAPI ImageList_SetBkColor(HANDLE list, COLORREF color);
IMPORT COLORREF WINAPI ImageList_GetBkColor(HANDLE list);
IMPORT BOOL WINAPI ImageList_SetIconSize(HANDLE list, int cx, int cy);
IMPORT BOOL WINAPI ImageList_GetIconSize(HANDLE list, int *cx, int *cy);
IMPORT int WINAPI ImageList_GetImageCount(HANDLE list);
IMPORT BOOL WINAPI ImageList_GetImageInfo(HANDLE list, int index, IMAGEINFO *info);
IMPORT BOOL WINAPI ImageList_Draw(HANDLE list, int index, HDC dc, int x, int y, UINT style);
IMPORT BOOL WINAPI ImageList_DrawEx(HANDLE list, int index, HDC dc, int x, int y, int cx, int cy, COLORREF back, COLORREF fore, UINT style);
IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bpp, const void *bits);
IMPORT HICON WINAPI CreateIconIndirect(ICONINFO *info);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);
IMPORT HICON WINAPI LoadIconA(HINSTANCE module, LPCSTR name);

#define MARK 1234u
#define CX 4
#define CY 3
#define ILC_MASK 0x0001u
#define CLR_NONE 0xFFFFFFFFu
#define CLR_DEFAULT 0xFF000000u
#define CLR_BACK 0x00203040u
#define SCREEN_W 12
#define SCREEN_H 6

static HDC screen;
static DWORD *shown;

static void value(const char *name, DWORD v) {
    put(" ");
    put(name);
    put("=");
    put_hex(v);
}

static void newline(void) {
    put("\r\n");
}

/* 答えと最後のエラー。 */
static void answer(const char *name, DWORD v) {
    DWORD error = GetLastError();
    put(name);
    value("answer", v);
    if (error != MARK) {
        value("error", error);
    }
    newline();
    SetLastError(MARK);
}

static HBITMAP section(int width, int height, DWORD **bits) {
    BITMAPINFOHEADER header = {sizeof(BITMAPINFOHEADER), 0, 0, 1, 32, BI_RGB, 0, 0, 0, 0, 0};
    header.width = width;
    header.height = -height;
    return CreateDIBSection(NULL, &header, DIB_RGB_COLORS, (LPVOID *)bits, NULL, 0);
}

/* `images` 枚分の色のビットマップ。`alpha` は画素の上の 8 ビットの作り方 (0 なら 0、1 なら 0xFF、2 なら位置で変わる)。 */
static HBITMAP colors(int width, int height, int first, int alpha) {
    DWORD *bits;
    HBITMAP bitmap = section(width, height, &bits);
    int x;
    int y;
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            DWORD image = (DWORD)(first + x / CX);
            DWORD high = alpha == 0 ? 0 : alpha == 1 ? 0xFFu : (DWORD)((x + y) % 4) * 0x55u;
            DWORD color = 0x400000u + image * 0x101000u + (DWORD)y * 0x2000u + (DWORD)(x % CX) * 0x30u;
            if (alpha == 2) {
                /* 混ぜる画素は前もって掛けておく。 */
                color = ((color >> 16 & 0xFFu) * high / 255u) << 16 | ((color >> 8 & 0xFFu) * high / 255u) << 8 | (color & 0xFFu) * high / 255u;
            }
            bits[y * width + x] = high << 24 | color;
        }
    }
    GdiFlush();
    return bitmap;
}

/* 市松のマスク (1 が透ける)。 */
static HBITMAP checker(int width, int height) {
    static BYTE bits[2 * 64];
    int x;
    int y;
    int row = (width + 15) / 16 * 2;
    for (y = 0; y < 2 * 64; y++) {
        bits[y] = 0;
    }
    for (y = 0; y < height; y++) {
        for (x = 0; x < width; x++) {
            if ((x + y) % 2 != 0) {
                bits[y * row + x / 8] |= (BYTE)(0x80 >> x % 8);
            }
        }
    }
    return CreateBitmap(width, height, 1, 1, bits);
}

static void show_strip(const char *name, HBITMAP bitmap, BOOL pixels) {
    static DWORD buffer[64 * 64];
    static BITMAPINFO256 info;
    unsigned char *raw = (unsigned char *)&info;
    BITMAP shape;
    HDC dc;
    DWORD i;
    put(name);
    if (bitmap == NULL) {
        put(" none\r\n");
        return;
    }
    shape.width = shape.height = 0;
    value("got", (DWORD)GetObjectA(bitmap, sizeof(shape), &shape));
    value("w", (DWORD)shape.width);
    value("h", (DWORD)shape.height);
    value("bytes", (DWORD)shape.width_bytes);
    value("bpp", shape.bits_pixel);
    value("bits", shape.bits != NULL);
    newline();
    if (!pixels || shape.width > 64 || shape.height > 64) {
        return;
    }
    for (i = 0; i < sizeof(info); i++) {
        raw[i] = 0;
    }
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = shape.width;
    info.header.height = -shape.height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    GetDIBits(dc, bitmap, 0, (UINT)shape.height, buffer, &info, DIB_RGB_COLORS);
    DeleteDC(dc);
    rows(name, buffer, shape.width, shape.width, shape.height);
}

static void show_list(HANDLE list, BOOL pixels) {
    IMAGEINFO info;
    int cx = 0x77;
    int cy = 0x77;
    info.image = info.mask = NULL;
    ImageList_GetIconSize(list, &cx, &cy);
    value("count", (DWORD)ImageList_GetImageCount(list));
    value("cx", (DWORD)cx);
    value("cy", (DWORD)cy);
    value("back", ImageList_GetBkColor(list));
    newline();
    if (ImageList_GetImageInfo(list, 0, &info)) {
        show_strip("  image", info.image, pixels);
        show_strip("  mask", info.mask, pixels);
    }
    SetLastError(MARK);
}

/* 作り方: 形の印と、大きさ・始めの数・増やす数。 */
static void create(const char *name, int cx, int cy, UINT flags, int initial, int grow) {
    HANDLE list;
    int added;
    int i;
    put("create.");
    put(name);
    value("cx", (DWORD)cx);
    value("cy", (DWORD)cy);
    value("flags", flags);
    value("initial", (DWORD)initial);
    value("grow", (DWORD)grow);
    SetLastError(MARK);
    list = ImageList_Create(cx, cy, flags, initial, grow);
    value("list", list != NULL);
    value("error", GetLastError());
    newline();
    if (list == NULL) {
        return;
    }
    SetLastError(MARK);
    /* 一枚ずつ足して、帯がいつどれだけ伸びるか。 */
    for (i = 0; i < 6 && cx == CX && cy == CY; i++) {
        IMAGEINFO info;
        HBITMAP image = colors(CX, CY, i, 0);
        SetLastError(MARK);
        added = ImageList_Add(list, image, NULL);
        value("add", (DWORD)added);
        value("error", GetLastError());
        DeleteObject(image);
        if (ImageList_GetImageInfo(list, i, &info)) {
            BITMAP shape;
            GetObjectA(info.image, sizeof(shape), &shape);
            value("h", (DWORD)shape.height);
            value("bpp", shape.bits_pixel);
            value("bits", shape.bits != NULL);
            value("mask", info.mask != NULL);
            value("left", (DWORD)info.rect.left);
            value("top", (DWORD)info.rect.top);
        }
        newline();
    }
    SetLastError(MARK);
    answer(" destroy", (DWORD)ImageList_Destroy(list));
}

static HANDLE three(UINT flags, int alpha, BOOL with_mask) {
    HANDLE list = ImageList_Create(CX, CY, flags, 3, 2);
    HBITMAP image = colors(CX * 3, CY, 0, alpha);
    HBITMAP mask = with_mask ? checker(CX * 3, CY) : NULL;
    SetLastError(MARK);
    answer(" add", (DWORD)ImageList_Add(list, image, mask));
    DeleteObject(image);
    if (mask != NULL) {
        DeleteObject(mask);
    }
    return list;
}

/* 足し方: 幅の違う・高さの違うビットマップと、NULL。 */
static void adds(UINT flags) {
    static const struct {
        const char *name;
        int width;
        int height;
        BOOL mask;
    } CASES[] = {
        {"one", CX, CY, TRUE}, {"nomask", CX, CY, FALSE}, {"three", CX * 3, CY, TRUE}, {"part", CX * 2 + 2, CY, TRUE},
        {"narrow", CX - 1, CY, TRUE}, {"tall", CX, CY + 2, TRUE}, {"short", CX, CY - 1, TRUE},
    };
    DWORD i;
    for (i = 0; i < sizeof(CASES) / sizeof(CASES[0]); i++) {
        HANDLE list = ImageList_Create(CX, CY, flags, 2, 1);
        HBITMAP image = colors(CASES[i].width, CASES[i].height, 1, 0);
        HBITMAP mask = CASES[i].mask ? checker(CASES[i].width, CASES[i].height) : NULL;
        put("add.");
        put(CASES[i].name);
        value("flags", flags);
        SetLastError(MARK);
        answer("", (DWORD)ImageList_Add(list, image, mask));
        show_list(list, TRUE);
        DeleteObject(image);
        if (mask != NULL) {
            DeleteObject(mask);
        }
        ImageList_Destroy(list);
    }
    {
        HANDLE list = ImageList_Create(CX, CY, flags, 2, 1);
        HBITMAP mask = checker(CX, CY);
        SetLastError(MARK);
        answer("add.null", (DWORD)ImageList_Add(list, NULL, NULL));
        show_list(list, TRUE);
        answer("add.onlymask", (DWORD)ImageList_Add(list, NULL, mask));
        show_list(list, TRUE);
        DeleteObject(mask);
        ImageList_Destroy(list);
    }
}

static void removes(void) {
    static const int INDICES[] = {3, -2, 1, 0, 1, 0, 0, -1};
    HANDLE list;
    DWORD i;
    put("remove\r\n");
    list = three(0x21u, 1, TRUE);
    for (i = 0; i < sizeof(INDICES) / sizeof(INDICES[0]); i++) {
        value("index", (DWORD)INDICES[i]);
        SetLastError(MARK);
        answer("", (DWORD)ImageList_Remove(list, INDICES[i]));
        show_list(list, TRUE);
    }
    ImageList_Destroy(list);
    list = three(0x21u, 0, TRUE);
    SetLastError(MARK);
    answer(" all", (DWORD)ImageList_Remove(list, -1));
    show_list(list, TRUE);
    {
        /* 消した後に足す。 */
        HBITMAP image = colors(CX * 2, CY, 5, 0);
        SetLastError(MARK);
        answer(" again", (DWORD)ImageList_Add(list, image, NULL));
        show_list(list, TRUE);
        DeleteObject(image);
    }
    ImageList_Destroy(list);
}

static void sizes(void) {
    HANDLE list;
    put("size\r\n");
    list = three(0x21u, 0, TRUE);
    SetLastError(MARK);
    answer(" same", (DWORD)ImageList_SetIconSize(list, CX, CY));
    show_list(list, FALSE);
    answer(" other", (DWORD)ImageList_SetIconSize(list, 6, 5));
    show_list(list, FALSE);
    {
        HBITMAP image = colors(12, 5, 0, 0);
        SetLastError(MARK);
        answer(" add", (DWORD)ImageList_Add(list, image, NULL));
        show_list(list, FALSE);
        DeleteObject(image);
    }
    SetLastError(MARK);
    answer(" zero", (DWORD)ImageList_SetIconSize(list, 0, 5));
    show_list(list, FALSE);
    answer(" negative", (DWORD)ImageList_SetIconSize(list, -3, 5));
    show_list(list, FALSE);
    ImageList_Destroy(list);
}

static void backs(void) {
    static const COLORREF COLORS[] = {CLR_BACK, CLR_NONE, CLR_DEFAULT, 0x01000002u, 0x12345678u, CLR_BACK};
    HANDLE list;
    DWORD i;
    put("back\r\n");
    list = three(0x21u, 0, TRUE);
    for (i = 0; i < sizeof(COLORS) / sizeof(COLORS[0]); i++) {
        value("color", COLORS[i]);
        SetLastError(MARK);
        answer("", (DWORD)ImageList_SetBkColor(list, COLORS[i]));
        show_list(list, i == 0);
    }
    ImageList_Destroy(list);
}

static void clear_screen(void) {
    int i;
    GdiFlush();
    for (i = 0; i < SCREEN_W * SCREEN_H; i++) {
        shown[i] = 0x00C0E0F0u;
    }
}

static void draw(HANDLE list, int index, int x, int y, int cx, int cy, COLORREF back, COLORREF fore, UINT style) {
    put(" draw");
    value("index", (DWORD)index);
    value("cx", (DWORD)cx);
    value("cy", (DWORD)cy);
    value("back", back);
    value("fore", fore);
    value("style", style);
    clear_screen();
    SetLastError(MARK);
    answer("", (DWORD)ImageList_DrawEx(list, index, screen, x, y, cx, cy, back, fore, style));
    GdiFlush();
    rows(" ", shown, SCREEN_W, SCREEN_W, SCREEN_H);
}

static void draws(const char *name, UINT flags, int alpha) {
    static const UINT STYLES[] = {0, 1, 2, 4, 6, 0x10, 0x11, 0x20, 0x21, 0x22, 0x24, 0x40};
    static const COLORREF FORES[] = {CLR_NONE, CLR_DEFAULT, 0x000000FFu};
    static const COLORREF BACKS[] = {CLR_NONE, CLR_DEFAULT, 0x0000FF00u};
    HANDLE list;
    DWORD i;
    DWORD j;
    put("draws.");
    put(name);
    newline();
    list = three(flags, alpha, (flags & ILC_MASK) != 0);
    show_list(list, TRUE);
    for (i = 0; i < sizeof(STYLES) / sizeof(STYLES[0]); i++) {
        draw(list, 1, 2, 1, 0, 0, CLR_NONE, CLR_NONE, STYLES[i]);
        draw(list, 1, 2, 1, 0, 0, 0x0000FF00u, 0x000000FFu, STYLES[i]);
    }
    for (i = 0; i < 3u; i++) {
        for (j = 0; j < 3u; j++) {
            draw(list, 1, 2, 1, 0, 0, BACKS[i], FORES[j], 0);
            draw(list, 1, 2, 1, 0, 0, BACKS[i], FORES[j], 4);
        }
    }
    ImageList_SetBkColor(list, CLR_BACK);
    for (i = 0; i < sizeof(STYLES) / sizeof(STYLES[0]); i++) {
        put(" plain");
        value("style", STYLES[i]);
        clear_screen();
        SetLastError(MARK);
        answer("", (DWORD)ImageList_Draw(list, 2, screen, 3, 2, STYLES[i]));
        GdiFlush();
        rows(" ", shown, SCREEN_W, SCREEN_W, SCREEN_H);
    }
    for (i = 0; i < 3u; i++) {
        draw(list, 1, 2, 1, 0, 0, BACKS[i], CLR_DEFAULT, 0);
    }
    ImageList_SetBkColor(list, CLR_NONE);
    /* 一部だけ、はみ出し、外の番号。 */
    draw(list, 0, 1, 1, 2, 0, CLR_NONE, CLR_NONE, 0);
    draw(list, 0, 1, 1, 0, 2, CLR_NONE, CLR_NONE, 0);
    draw(list, 0, 1, 1, 6, 5, CLR_NONE, CLR_NONE, 0);
    draw(list, 0, 1, 1, -2, 2, CLR_NONE, CLR_NONE, 0);
    draw(list, 0, -2, -1, 0, 0, CLR_NONE, CLR_NONE, 0);
    draw(list, 0, 10, 4, 0, 0, CLR_NONE, CLR_NONE, 0);
    draw(list, 3, 1, 1, 0, 0, CLR_NONE, CLR_NONE, 0);
    draw(list, -1, 1, 1, 0, 0, CLR_NONE, CLR_NONE, 0);
    SetLastError(MARK);
    answer(" nodc", (DWORD)ImageList_DrawEx(list, 0, NULL, 0, 0, 0, 0, CLR_NONE, CLR_NONE, 0));
    ImageList_Destroy(list);
}

static HICON icon_of(int width, int height, int alpha) {
    ICONINFO info;
    HICON icon;
    info.icon = TRUE;
    info.x = info.y = 0;
    info.mask = checker(width, height);
    info.color = colors(width, height, 6, alpha);
    icon = CreateIconIndirect(&info);
    DeleteObject(info.mask);
    DeleteObject(info.color);
    return icon;
}

static void icons(UINT flags) {
    static const int INDICES[] = {-1, 0, 2, -1, 9, -2};
    HICON same = icon_of(CX, CY, 0);
    HICON opaque = icon_of(CX, CY, 1);
    HICON big = icon_of(CX * 2, CY * 2, 0);
    HICON small = icon_of(CX / 2, CY, 0);
    HANDLE list;
    DWORD i;
    put("icons");
    value("flags", flags);
    newline();
    list = three(flags, 0, (flags & ILC_MASK) != 0);
    for (i = 0; i < sizeof(INDICES) / sizeof(INDICES[0]); i++) {
        value("index", (DWORD)INDICES[i]);
        SetLastError(MARK);
        answer("", (DWORD)ImageList_ReplaceIcon(list, INDICES[i], i == 3u ? opaque : same));
        show_list(list, TRUE);
    }
    answer(" big", (DWORD)ImageList_ReplaceIcon(list, 0, big));
    show_list(list, TRUE);
    answer(" small", (DWORD)ImageList_ReplaceIcon(list, 1, small));
    show_list(list, TRUE);
    answer(" null", (DWORD)ImageList_ReplaceIcon(list, 0, NULL));
    answer(" nullnew", (DWORD)ImageList_ReplaceIcon(list, -1, NULL));
    show_list(list, FALSE);
    ImageList_Destroy(list);
    DestroyIcon(same);
    DestroyIcon(opaque);
    DestroyIcon(big);
    DestroyIcon(small);
}

static void nulls(void) {
    HBITMAP image = colors(CX, CY, 0, 0);
    HICON icon = LoadIconA(NULL, (LPCSTR)32512);
    SetLastError(MARK);
    answer("null.add", (DWORD)ImageList_Add(NULL, image, NULL));
    answer("null.icon", (DWORD)ImageList_ReplaceIcon(NULL, -1, icon));
    answer("null.remove", (DWORD)ImageList_Remove(NULL, -1));
    answer("null.back", (DWORD)ImageList_SetBkColor(NULL, 0));
    answer("null.size", (DWORD)ImageList_SetIconSize(NULL, 1, 1));
    answer("null.draw", (DWORD)ImageList_Draw(NULL, 0, screen, 0, 0, 0));
    answer("null.drawex", (DWORD)ImageList_DrawEx(NULL, 0, screen, 0, 0, 0, 0, CLR_NONE, CLR_NONE, 0));
    DeleteObject(image);
}

void entry(void) {
    static const UINT KINDS[] = {0, 4, 8, 0x10, 0x18, 0x20, 0xFE};
    DWORD i;
    HBITMAP bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imageops: start\r\n");
    screen = CreateCompatibleDC(NULL);
    bitmap = section(SCREEN_W, SCREEN_H, &shown);
    SelectObject(screen, bitmap);
    SetLastError(MARK);
    nulls();
    create("first", CX, CY, 0x21u, 4, 4);
    for (i = 0; i < sizeof(KINDS) / sizeof(KINDS[0]); i++) {
        create("plain", CX, CY, KINDS[i], 4, 1);
        create("mask", CX, CY, KINDS[i] | ILC_MASK, 4, 1);
    }
    create("initial0", CX, CY, 0x21u, 0, 1);
    create("initial1", CX, CY, 0x21u, 1, 0);
    create("initial5", CX, CY, 0x21u, 5, 5);
    create("grow3", CX, CY, 0x21u, 2, 3);
    create("grow-1", CX, CY, 0x21u, 2, -1);
    create("grow300", CX, CY, 0x21u, 2, 300);
    create("initial-1", CX, CY, 0x21u, -1, 1);
    create("width0", 0, CY, 0x21u, 1, 1);
    create("height0", CX, 0, 0x21u, 1, 1);
    create("both0", 0, 0, 0x21u, 1, 1);
    create("width-1", -1, CY, 0x21u, 1, 1);
    create("height-1", CX, -1, 0x21u, 1, 1);
    create("flag2", CX, CY, 0x23u, 1, 1);
    create("flag28", CX, CY, 0x29u, 1, 1);
    adds(0x21u);
    adds(0x20u);
    adds(0x19u);
    adds(0xFFu);
    adds(0x01u);
    removes();
    sizes();
    backs();
    draws("section", 0x21u, 0);
    draws("opaque", 0x21u, 1);
    draws("alpha", 0x21u, 2);
    draws("nomask", 0x20u, 0);
    draws("alphanomask", 0x20u, 2);
    draws("rgb24", 0x19u, 0);
    draws("device", 0xFFu, 0);
    icons(0x21u);
    icons(0x20u);
    icons(0xFFu);
    put("imageops: end\r\n");
    ExitProcess(42);
}
