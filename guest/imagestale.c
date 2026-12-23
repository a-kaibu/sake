/*
 * comctl32 の 16 ビットの画像の並びで、混ぜる枠に前の画素がいつ残るかを問うゲスト。
 *
 * 並びに一続きの描き方を頼み、毎回、空いた枠 (3 枚目と 4 枚目) の画素を見せる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "imagelist.h"

IMPORT BOOL WINAPI ImageList_SetIconSize(HANDLE list, int cx, int cy);

/* 空いた枠の 2 行目の画素。 */
static void spare(HANDLE list) {
    static DWORD buffer[64 * 64];
    static BITMAPINFO256 info;
    IMAGEINFO strip;
    BITMAP shape;
    HDC dc;
    int x;
    if (!ImageList_GetImageInfo(list, 0, &strip)) {
        put("none");
        return;
    }
    GetObjectA(strip.image, sizeof(shape), &shape);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = shape.width;
    info.header.height = -shape.height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    GetDIBits(dc, strip.image, 0, (UINT)shape.height, buffer, &info, DIB_RGB_COLORS);
    DeleteDC(dc);
    for (x = 2 * CX; x < shape.width; x++) {
        put(" ");
        put_hex(buffer[shape.width + x]);
    }
}

/*
 * 一続きの頼みの文字。
 * f: 番号 0 を色と 1/4 で混ぜる。h: 番号 0 を色と半分。n: 番号 1 を色なしで半分。
 * t: n を高さ 5 で。w: n を幅 9 で。b: n を 6x5 で。T: h を高さ 5 で。B: h を 6x5 で。
 * s: n を 5x4 で。q: n を割合 1/4 で高さ 5 で。F: f を幅 8 で。W: h を幅 9 で。
 * a: 画像を 1 枚足す。r: 番号 0 を除く。z: 画像の大きさを変えて戻す。x: もう一つの並びに替える。
 * p: 番号 1 を普通に描く。c: 背景の色を決める。C: 背景の色を無くす。
 */
static const char *const PLANS[] = {
    "nb", "fb", "hb", "fbfb", "fbfbfb", "ftft", "fwfw", "fTfT", "fBfB", "fbfTfw",
    "cfb", "cfbfb", "cfbcfb", "cnnfbcnnfbCnnfbcnnfb", "nnfbnnfb", "nfbnfb", "nfb", "nnfb", "cnnfb", "cnfb", "cnb", "cbfb", "fpb", "fpbfpb", "fcb", "fCb", "fcbfcb", "ffb", "hhb", "fbn", "fbfbn", "tftft", "fnbn",
    "fbfwfbfw", "fwftfwft", "fbfsft", "fsfbfs", "FtFt", "Fw", "Fb", "FsFs", "fqfq", "fWfw", "fWfb", "fwfWfw", "fbafb", "fbrafb", "fbaaafbfb", "fbzaafbfb", "fbxfbxfbxfb", "xfbxfb",
};

static void grow(HANDLE list, int count) {
    HBITMAP image = colors(CX * count, CY, 0, 0);
    ImageList_Add(list, image, NULL);
    DeleteObject(image);
}

static void plan(UINT flags, const char *steps) {
    HANDLE list = ImageList_Create(CX, CY, flags, 3, 4);
    HANDLE other = ImageList_Create(CX, CY, flags, 3, 4);
    grow(list, 2);
    grow(other, 2);
    put("plan ");
    put(steps);
    value("flags", flags);
    newline();
    for (; *steps != 0; steps++) {
        char name[2];
        int i;
        name[0] = *steps;
        name[1] = 0;
        GdiFlush();
        for (i = 0; i < SCREEN_W * SCREEN_H; i++) {
            shown[i] = 0x00102030u;
        }
        switch (*steps) {
        case 'f': ImageList_DrawEx(list, 0, screen, 0, 0, 0, 0, CLR_NONE, CLR_BACK, ILD_BLEND25); break;
        case 'h': ImageList_DrawEx(list, 0, screen, 0, 0, 0, 0, CLR_NONE, CLR_BACK, ILD_BLEND50); break;
        case 'n': ImageList_DrawEx(list, 1, screen, 0, 0, 0, 0, CLR_NONE, CLR_NONE, ILD_BLEND50); break;
        case 't': ImageList_DrawEx(list, 1, screen, 0, 0, 4, 5, CLR_NONE, CLR_NONE, ILD_BLEND50); break;
        case 'w': ImageList_DrawEx(list, 1, screen, 0, 0, 9, 3, CLR_NONE, CLR_NONE, ILD_BLEND50); break;
        case 'b': ImageList_DrawEx(list, 1, screen, 0, 0, 6, 5, CLR_NONE, CLR_NONE, ILD_BLEND50); break;
        case 'T': ImageList_DrawEx(list, 0, screen, 0, 0, 4, 5, CLR_NONE, CLR_BACK, ILD_BLEND50); break;
        case 'B': ImageList_DrawEx(list, 0, screen, 0, 0, 6, 5, CLR_NONE, CLR_BACK, ILD_BLEND50); break;
        case 's': ImageList_DrawEx(list, 1, screen, 0, 0, 5, 4, CLR_NONE, CLR_NONE, ILD_BLEND50); break;
        case 'q': ImageList_DrawEx(list, 1, screen, 0, 0, 4, 5, CLR_NONE, CLR_NONE, ILD_BLEND25); break;
        case 'F': ImageList_DrawEx(list, 0, screen, 0, 0, 8, 3, CLR_NONE, CLR_BACK, ILD_BLEND25); break;
        case 'W': ImageList_DrawEx(list, 0, screen, 0, 0, 9, 3, CLR_NONE, CLR_BACK, ILD_BLEND50); break;
        case 'a': grow(list, 1); break;
        case 'r': ImageList_Remove(list, 0); break;
        case 'z': ImageList_SetIconSize(list, CX + 1, CY); ImageList_SetIconSize(list, CX, CY); break;
        case 'x': {
            HANDLE kept = list;
            list = other;
            other = kept;
            break;
        }
        case 'p': ImageList_DrawEx(list, 1, screen, 0, 0, 0, 0, CLR_NONE, CLR_NONE, 0); break;
        case 'c': ImageList_SetBkColor(list, CLR_BACK); break;
        case 'C': ImageList_SetBkColor(list, CLR_NONE); break;
        }
        GdiFlush();
        put(" ");
        put(name);
        spare(list);
        put(" |");
        for (i = 0; i < 7; i++) {
            put(" ");
            put_hex(shown[SCREEN_W + i]);
        }
        newline();
    }
    ImageList_Destroy(list);
    ImageList_Destroy(other);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_screen();
    put("imagestale: start\r\n");
    for (i = 0; i < sizeof(PLANS) / sizeof(PLANS[0]); i++) {
        plan(0x10, PLANS[i]);
    }
    /* 同じ一続きを 2 度目に問う。 */
    plan(0x10, "cnnfbcnnfbCnnfbcnnfb");
    plan(0x11, "nb");
    plan(0x11, "fbfb");
    put("imagestale: end\r\n");
    ExitProcess(42);
}
