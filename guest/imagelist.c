/*
 * comctl32 の画像の並び (ImageList_Read・ImageList_GetIconSize・ImageList_GetImageCount・ImageList_GetBkColor・
 * ImageList_GetImageInfo・ImageList_Destroy) を問うゲスト。Delphi の TImageList は資源の中の流れを
 * ImageList_Read で読む。
 *
 * ゲストが作った IStream を渡し、comctl32 が呼ぶ手続きと頼むバイト数と、読んだ後の並びの大きさ・数・背景色・
 * 画像の枠・ビットマップの形 (GetObjectA) を書く。流れの形は 28 バイトの見出し、色のビットマップ、
 * (ILC_MASK なら) 1 ビットのマスクのビットマップで、どちらも BITMAPFILEHEADER と BITMAPINFOHEADER が先に付く。
 * 途中で終わる流れと、見出しの目印・版・大きさの違う流れも渡す。
 */
#include "gdi.h"
#include "liststream.h"

typedef struct {
    HBITMAP image;
    HBITMAP mask;
    int unused1;
    int unused2;
    RECT rect;
} IMAGEINFO;

IMPORT int WINAPI GetDIBits(HDC dc, HBITMAP bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT HANDLE WINAPI ImageList_Read(Stream *stream);
IMPORT BOOL WINAPI ImageList_Destroy(HANDLE list);
IMPORT int WINAPI ImageList_GetImageCount(HANDLE list);
IMPORT COLORREF WINAPI ImageList_GetBkColor(HANDLE list);
IMPORT BOOL WINAPI ImageList_GetIconSize(HANDLE list, int *cx, int *cy);
IMPORT BOOL WINAPI ImageList_GetImageInfo(HANDLE list, int index, IMAGEINFO *info);

#define MARK 1234u
#define KEEP 0x7FFFFFFFu

/* 流れの後ろに足すバイトの数。 */
static DWORD tail;

/* 画素を 32 ビットで GetDIBits で読み、行ごとの初めの三つの画素と全ての画素の要約を書く。 */
static void show_pixels(HBITMAP bitmap, LONG width, LONG height) {
    static BITMAPINFO256 info;
    static DWORD pixels[64 * 144];
    HDC dc = CreateCompatibleDC(NULL);
    LONG x;
    LONG y;
    int got;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = -height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    got = GetDIBits(dc, bitmap, 0, (UINT)height, pixels, &info, DIB_RGB_COLORS);
    put_value("  lines", (DWORD)got);
    put("\r\n");
    for (y = 0; y < height; y++) {
        DWORD hash = 2166136261u;
        for (x = 0; x < width; x++) {
            hash = (hash ^ pixels[y * width + x]) * 16777619u;
        }
        put("  ");
        put_hex(pixels[y * width]);
        put(" ");
        put_hex(pixels[y * width + 1]);
        put(" ");
        put_hex(pixels[y * width + 2]);
        put_value(" hash", hash);
        put("\r\n");
    }
    DeleteDC(dc);
}

static void show_bitmap(const char *name, HBITMAP bitmap) {
    BITMAP shape;
    put(name);
    if (bitmap == NULL) {
        put("=none\r\n");
        return;
    }
    shape.width = 0;
    put_value(" object", (DWORD)GetObjectA(bitmap, sizeof(shape), &shape));
    put_value(" width", (DWORD)shape.width);
    put_value(" height", (DWORD)shape.height);
    put_value(" row", (DWORD)shape.width_bytes);
    put_value(" planes", shape.planes);
    put_value(" bpp", shape.bits_pixel);
    put_value(" bits", shape.bits != NULL);
    put("\r\n");
    show_pixels(bitmap, shape.width, shape.height);
}

static void show_info(HANDLE list, int index) {
    IMAGEINFO info;
    BOOL got;
    info.rect.left = info.rect.top = info.rect.right = info.rect.bottom = 77;
    info.image = info.mask = NULL;
    info.unused1 = info.unused2 = 77;
    SetLastError(MARK);
    got = ImageList_GetImageInfo(list, index, &info);
    put_value(" info index", (DWORD)index);
    put_value(" got", (DWORD)got);
    put_value(" error", GetLastError());
    put_value(" unused1", (DWORD)info.unused1);
    put_value(" unused2", (DWORD)info.unused2);
    put_value(" left", (DWORD)info.rect.left);
    put_value(" top", (DWORD)info.rect.top);
    put_value(" right", (DWORD)info.rect.right);
    put_value(" bottom", (DWORD)info.rect.bottom);
    put("\r\n");
    if (index == 0) {
        show_bitmap(" image", info.image);
        show_bitmap(" mask", info.mask);
    }
}

/* 作った流れを `bytes` バイトで切って読ませる。 */
static void read_list(const char *name, DWORD bytes, BOOL detail) {
    HANDLE list;
    int cx = 77;
    int cy = 77;
    BOOL got;
    DWORD i;
    if (bytes != KEEP) {
        size = bytes;
    }
    for (i = 0; i < tail; i++) {
        data[size++] = (BYTE)(0x11u * (i % 15 + 1));
    }
    at = 0;
    loud = detail;
    put(name);
    put_value(" size", size);
    put("\r\n");
    SetLastError(MARK);
    list = ImageList_Read(&stream);
    put_value(" list", list != NULL);
    put_value(" error", GetLastError());
    put_value(" at", at);
    put("\r\n");
    loud = FALSE;
    if (list == NULL) {
        return;
    }
    SetLastError(MARK);
    got = ImageList_GetIconSize(list, &cx, &cy);
    put_value(" size got", (DWORD)got);
    put_value(" cx", (DWORD)cx);
    put_value(" cy", (DWORD)cy);
    put_value(" error", GetLastError());
    put_value(" count", (DWORD)ImageList_GetImageCount(list));
    put_value(" background", ImageList_GetBkColor(list));
    put_value(" error", GetLastError());
    put("\r\n");
    if (detail) {
        show_info(list, 0);
        show_info(list, 5);
        show_info(list, ImageList_GetImageCount(list) - 1);
        show_info(list, ImageList_GetImageCount(list));
        show_info(list, -1);
    }
    SetLastError(MARK);
    got = ImageList_Destroy(list);
    put_value(" destroy", (DWORD)got);
    put_value(" error", GetLastError());
    put("\r\n");
}

static const Head BIG = {0x4C49u, 0x0101u, 29, 34, 4, 16, 16, 0xFFFFFFFFu, 0x10FFu};

void entry(void) {
    Head head;
    DWORD full;
    DWORD i;
    int cx = 77;
    int cy = 77;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imagelist: start\r\n");
    whole(&SMALL, 32);
    read_list("small", KEEP, TRUE);
    whole(&BIG, 32);
    read_list("big", KEEP, TRUE);
    /* 一度目と二度目で最後のエラーと呼び方が同じか。 */
    whole(&SMALL, 32);
    read_list("small.again", KEEP, FALSE);
    head = SMALL;
    head.background = 0x00112233u;
    whole(&head, 32);
    read_list("background", KEEP, FALSE);
    head = SMALL;
    head.flags = 0x0021u;
    whole(&head, 32);
    read_list("flags.color32_mask", KEEP, FALSE);
    head.flags = 0x0020u;
    whole(&head, 32);
    read_list("flags.color32", KEEP, FALSE);
    head = SMALL;
    head.magic = 0x4C48u;
    whole(&head, 32);
    read_list("magic", KEEP, TRUE);
    head = SMALL;
    head.version = 0x0102u;
    whole(&head, 32);
    read_list("version.0102", KEEP, TRUE);
    head.version = 0x0100u;
    whole(&head, 32);
    read_list("version.0100", KEEP, TRUE);
    head = SMALL;
    head.count = 0;
    whole(&head, 32);
    read_list("count.zero", KEEP, FALSE);
    whole(&SMALL, 32);
    data[28] = 'X';
    read_list("bitmap.magic", KEEP, TRUE);
    whole(&SMALL, 32);
    full = size;
    for (i = 0; i < 2; i++) {
        static const DWORD cuts[] = {0, 1, 27, 28, 29, 41, 42, 81, 82, 83, 6993, 6994, 7007, 7008, 7047, 7048, 7055, 7056, 7343};
        DWORD k;
        short_answer = i == 0 ? 1 : (LONG)E_FAIL_;
        put_value("short answer", (DWORD)short_answer);
        put("\r\n");
        for (k = 0; k < sizeof(cuts) / sizeof(cuts[0]); k++) {
            whole(&SMALL, 32);
            read_list("cut", cuts[k], FALSE);
        }
    }
    line("full", full);
    whole(&SMALL, 32);
    read_list("end.fail", KEEP, TRUE);
    short_answer = 1;
    whole(&SMALL, 32);
    read_list("end.false", KEEP, FALSE);
    short_answer = 0;
    for (tail = 1; tail <= 64; tail += tail == 1 ? 21 : 42) {
        whole(&SMALL, 32);
        read_list("tail", KEEP, TRUE);
    }
    tail = 0;
    high = 0x80;
    whole(&SMALL, 32);
    read_list("alpha", KEEP, TRUE);
    high = 0;
    whole(&SMALL, 24);
    read_list("bpp24", KEEP, TRUE);
    whole(&SMALL, 8);
    read_list("bpp8", KEEP, TRUE);
    head = SMALL;
    head.flags = 0x0021u;
    whole(&head, 32);
    read_list("flags.color32_mask.detail", KEEP, TRUE);
    head.flags = 0x0020u;
    whole(&head, 32);
    read_list("flags.color32.detail", KEEP, TRUE);
    head = SMALL;
    head.count = 10;
    whole(&head, 32);
    read_list("count.over", KEEP, TRUE);
    SetLastError(MARK);
    line("null.size", (DWORD)ImageList_GetIconSize(NULL, &cx, &cy));
    line("null.size.error", GetLastError());
    line("null.cx", (DWORD)cx);
    SetLastError(MARK);
    line("null.count", (DWORD)ImageList_GetImageCount(NULL));
    line("null.count.error", GetLastError());
    SetLastError(MARK);
    line("null.background", ImageList_GetBkColor(NULL));
    line("null.background.error", GetLastError());
    SetLastError(MARK);
    line("null.destroy", (DWORD)ImageList_Destroy(NULL));
    line("null.destroy.error", GetLastError());
    put("imagelist: end\r\n");
    ExitProcess(42);
}
