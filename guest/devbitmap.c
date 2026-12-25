/*
 * 画面と同じ形式のビットマップ (CreateCompatibleBitmap) の画素の縦断シナリオ。吉里吉里2 は画面の DC から 1x1 の
 * ビットマップを作ってメモリ DC に選び、SetPixel と GetPixel で画面の色の深さを確かめる。
 *
 * - CreateCompatibleBitmap(画面の DC) の GetObjectA (BITMAP の欄) と、メモリ DC から作ったもの (白黒)。
 * - メモリ DC に選んだ時の前のビットマップ、最初の画素、SetPixel の答えと GetPixel の値 (吉里吉里2 の値と、色の丸め)、
 *   範囲の外の画素、別の DC に選ぶ、戻した後に消す、白黒のビットマップの色の閾。
 * - 装置のビットマップの GetObjectA の BITMAP でない大きさ (DIBSECTION の 84、32・100・23・1・0)。
 * - PatBlt (WHITENESS・BLACKNESS・PATCOPY・DSTINVERT・PATINVERT、面からはみ出す矩形、面の外の矩形) の答えと画素。
 *   白黒のビットマップへ灰色のブラシ (0x808080 と 0x7F7F7F) で塗った 2 行の画素 (網かけになるか)。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"
IMPORT LONG WINAPI GetBitmapBits(HANDLE bmp, LONG count, void *bits);
IMPORT LONG WINAPI SetBitmapBits(HANDLE bmp, DWORD count, const void *bits);
IMPORT HANDLE WINAPI CreateBitmap(int w, int h, unsigned planes, unsigned bits, const void *data);

typedef struct {
    LONG type;
    LONG width;
    LONG height;
    LONG width_bytes;
    unsigned short planes;
    unsigned short bits_pixel;
    void *bits;
} BITMAP_INFO;

IMPORT HANDLE WINAPI GetDC(HANDLE hwnd);
IMPORT int WINAPI ReleaseDC(HANDLE hwnd, HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleBitmap(HANDLE dc, int width, int height);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT int WINAPI GetObjectA(HANDLE object, int size, void *out);
IMPORT DWORD WINAPI SetPixel(HANDLE dc, int x, int y, DWORD color);
IMPORT DWORD WINAPI GetPixel(HANDLE dc, int x, int y);
IMPORT BOOL WINAPI PatBlt(HANDLE dc, int x, int y, int width, int height, DWORD rop);
IMPORT HANDLE WINAPI CreateSolidBrush(DWORD color);
IMPORT HANDLE WINAPI CreateHatchBrush(int style, DWORD color);

#define MARK 1234u

static void describe(const char *name, HANDLE bitmap) {
    BITMAP_INFO info;
    int answer;
    info.type = 0x11111111;
    info.bits = (void *)0x22222222;
    SetLastError(MARK);
    answer = GetObjectA(bitmap, sizeof info, &info);
    put(name);
    put(" answer=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(" type=");
    put_hex((DWORD)info.type);
    put(" width=");
    put_hex((DWORD)info.width);
    put(" height=");
    put_hex((DWORD)info.height);
    put(" width_bytes=");
    put_hex((DWORD)info.width_bytes);
    put(" planes=");
    put_hex(info.planes);
    put(" bits_pixel=");
    put_hex(info.bits_pixel);
    put(" bits=");
    put_hex((DWORD)info.bits);
    put("\r\n");
}

/* 大きさ size の GetObjectA の答えと最後のエラー、0xEE で埋めた 100 バイトのうち書かれたバイトの数と先頭の 2 語。 */
static void sized(const char *name, HANDLE bitmap, int size) {
    unsigned char buffer[100];
    int answer;
    int i;
    int written = 0;
    for (i = 0; i < 100; i++) {
        buffer[i] = 0xEE;
    }
    SetLastError(MARK);
    answer = GetObjectA(bitmap, size, buffer);
    for (i = 0; i < 100; i++) {
        if (buffer[i] != 0xEE) {
            written = i + 1;
        }
    }
    put(name);
    put(" answer=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put(" written_to=");
    put_hex((DWORD)written);
    put(" width=");
    put_hex(buffer[4] | buffer[5] << 8);
    put("\r\n");
}

#define WHITENESS 0x00FF0062u
#define BLACKNESS 0x00000042u
#define PATCOPY 0x00F00021u
#define PATINVERT 0x005A0049u
#define DSTINVERT 0x00550009u

/* PatBlt の答えと最後のエラー、行 y の x0 から 4 つの画素。 */
static void blit(const char *name, HANDLE dc, int x, int y, int width, int height, DWORD rop, int row) {
    int i;
    SetLastError(MARK);
    put(name);
    put(" answer=");
    put_hex((DWORD)PatBlt(dc, x, y, width, height, rop));
    put(" error=");
    put_hex(GetLastError());
    put(" row=");
    for (i = 0; i < 4; i++) {
        put_hex(GetPixel(dc, i, row));
        put(i < 3 ? "," : "");
    }
    put("\r\n");
}

static void pixel(const char *name, HANDLE dc, int x, int y, DWORD color) {
    DWORD set;
    DWORD got;
    SetLastError(MARK);
    set = SetPixel(dc, x, y, color);
    put(name);
    put(" set=");
    put_hex(set);
    put(" error=");
    put_hex(GetLastError());
    SetLastError(MARK);
    got = GetPixel(dc, x, y);
    put(" got=");
    put_hex(got);
    put(" got.error=");
    put_hex(GetLastError());
    put("\r\n");
}

/* 16x16 の白黒のビットマップにブラシで塗って、生のビット (行ごとに 2 バイト・MSB が左) を書く。 */
static void sweep(const char *name, HANDLE dc, HANDLE bitmap, HANDLE brush) {
    unsigned char bits[32];
    char hex[3];
    static const char hexd[] = "0123456789abcdef";
    int i;
    HANDLE old = SelectObject(dc, brush);
    hex[2] = 0;
    SetLastError(MARK);
    PatBlt(dc, 0, 0, 16, 16, PATCOPY);
    SelectObject(dc, old);
    memset(bits, 0, sizeof(bits));
    GetBitmapBits(bitmap, 32, bits);
    put(name);
    put("=");
    for (i = 0; i < 32; i++) {
        hex[0] = hexd[(bits[i] >> 4) & 15];
        hex[1] = hexd[bits[i] & 15];
        put(hex);
    }
    put("\r\n");
}

void entry(void) {
    HANDLE screen;
    HANDLE memory;
    HANDLE other;
    HANDLE bitmap;
    HANDLE wide;
    HANDLE mono;
    HANDLE previous;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("devbitmap: start\r\n");
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(screen);
    other = CreateCompatibleDC(screen);

    SetLastError(MARK);
    bitmap = CreateCompatibleBitmap(screen, 1, 1);
    line("create.ok", bitmap != NULL);
    line("create.error", GetLastError());
    describe("object", bitmap);
    sized("object.dibsection", bitmap, 84);
    sized("object.size32", bitmap, 32);
    sized("object.size100", bitmap, 100);
    sized("object.size23", bitmap, 23);
    sized("object.size1", bitmap, 1);
    sized("object.size0", bitmap, 0);
    wide = CreateCompatibleBitmap(screen, 5, 3);
    describe("object.wide", wide);
    mono = CreateCompatibleBitmap(memory, 4, 2);
    describe("object.mono", mono);

    SetLastError(MARK);
    previous = SelectObject(memory, bitmap);
    line("select.ok", previous != NULL);
    line("select.error", GetLastError());
    SetLastError(MARK);
    line("first.pixel", GetPixel(memory, 0, 0));
    line("first.error", GetLastError());
    pixel("krkr.fe", memory, 0, 0, 0xFE0000u);
    pixel("krkr.ff", memory, 0, 0, 0xFF0000u);
    pixel("black", memory, 0, 0, 0);
    pixel("mixed", memory, 0, 0, 0x123456u);
    pixel("palette_index", memory, 0, 0, 0x01000005u);
    pixel("palette_rgb", memory, 0, 0, 0x02336699u);
    pixel("outside", memory, 1, 0, 0x00FF00u);
    pixel("negative", memory, -1, 0, 0x00FF00u);

    SetLastError(MARK);
    line("select.other", SelectObject(other, bitmap) != NULL);
    line("select.other.error", GetLastError());
    SetLastError(MARK);
    line("restore", SelectObject(memory, previous) == bitmap);
    SetLastError(MARK);
    line("delete", DeleteObject(bitmap));
    line("delete.error", GetLastError());

    SelectObject(memory, wide);
    SetLastError(MARK);
    line("wide.first", GetPixel(memory, 4, 2));
    pixel("wide.corner", memory, 4, 2, 0x00ABCDEFu);
    line("wide.other", GetPixel(memory, 3, 2));
    {
        HANDLE brush = CreateSolidBrush(0x123456u);
        HANDLE old_brush = SelectObject(memory, brush);
        blit("blt.white", memory, 0, 0, 5, 3, WHITENESS, 0);
        blit("blt.black", memory, 0, 1, 5, 1, BLACKNESS, 1);
        blit("blt.patcopy", memory, 1, 0, 2, 1, PATCOPY, 0);
        blit("blt.dstinvert", memory, 1, 0, 1, 1, DSTINVERT, 0);
        blit("blt.patinvert", memory, 2, 0, 2, 1, PATINVERT, 0);
        blit("blt.clipped", memory, 3, 2, 9, 9, BLACKNESS, 2);
        blit("blt.outside", memory, 7, 0, 2, 2, BLACKNESS, 0);
        SelectObject(memory, old_brush);
        DeleteObject(brush);
    }
    SelectObject(memory, previous);
    DeleteObject(wide);

    SelectObject(memory, mono);
    pixel("mono.white", memory, 1, 1, 0xFFFFFFu);
    pixel("mono.gray", memory, 1, 1, 0x808080u);
    pixel("mono.dark", memory, 1, 1, 0x7F7F7Fu);
    {
        HANDLE gray = CreateSolidBrush(0x808080u);
        HANDLE dark = CreateSolidBrush(0x7F7F7Fu);
        HANDLE old_brush = SelectObject(memory, gray);
        blit("mono.blt.black", memory, 0, 0, 4, 2, BLACKNESS, 0);
        blit("mono.blt.gray", memory, 0, 0, 4, 2, PATCOPY, 0);
        blit("mono.blt.gray.row1", memory, 0, 0, 0, 0, PATCOPY, 1);
        SelectObject(memory, dark);
        blit("mono.blt.dark", memory, 0, 0, 4, 2, PATCOPY, 0);
        blit("mono.blt.dark.row1", memory, 0, 0, 0, 0, PATCOPY, 1);
        blit("mono.blt.invert", memory, 0, 0, 2, 2, DSTINVERT, 0);
        SelectObject(memory, old_brush);
        DeleteObject(gray);
        DeleteObject(dark);
    }

    /* 単色ブラシの秩序ディザの掃引: 16x16 の白黒に塗って生のビットを写す。
       灰色の境界 (02・03・07・fc) と原色 (輝度の重みづけの判別) を抑える。 */
    {
        HANDLE mono16 = CreateBitmap(16, 16, 1, 1, NULL);
        HANDLE prev16 = SelectObject(memory, mono16);
        HANDLE brush;
        brush = CreateSolidBrush(0x000000u); sweep("sm.black", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0x020202u); sweep("sm.g02", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0x030303u); sweep("sm.g03", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0x070707u); sweep("sm.g07", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0x404040u); sweep("sm.g40", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0x7f7f7fu); sweep("sm.g7f", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0x808080u); sweep("sm.g80", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0xc0c0c0u); sweep("sm.gc0", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0xfcfcfcu); sweep("sm.gfc", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0xffffffu); sweep("sm.white", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0x0000ffu); sweep("sm.red", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0x00ff00u); sweep("sm.green", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0xff0000u); sweep("sm.blue", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0x00ffffu); sweep("sm.yellow", memory, mono16, brush); DeleteObject(brush);
        brush = CreateSolidBrush(0xff00ffu); sweep("sm.magenta", memory, mono16, brush); DeleteObject(brush);

        /* 網かけのブラシ: 前景は平均の明るさで snap される (ディザにならない)。 */
        brush = CreateHatchBrush(0, 0x0000ffu); sweep("hm.horz_red", memory, mono16, brush); DeleteObject(brush);
        brush = CreateHatchBrush(0, 0x00ff00u); sweep("hm.horz_green", memory, mono16, brush); DeleteObject(brush);
        brush = CreateHatchBrush(4, 0xffffffu); sweep("hm.cross_white", memory, mono16, brush); DeleteObject(brush);

        SelectObject(memory, prev16);
        DeleteObject(mono16);
    }
    SelectObject(memory, previous);
    DeleteObject(mono);


    /* GetBitmapBits / SetBitmapBits: 白黒と色のビットマップのビット列の読み書き。 */
    {
        /* 白黒 16x2: 行は WORD 揃えのはず */
        static const unsigned char mono_bits[8] = {0xAA, 0x55, 0x0F, 0xF0, 0xFF, 0x00, 0x81, 0x81};
        unsigned char got[32];
        unsigned char set_bits[8] = {0xFF, 0xFF, 0x00, 0x00, 0x0F, 0x0F, 0xF0, 0xF0};
        HANDLE mb = CreateBitmap(16, 2, 1, 1, mono_bits);
        int i;
        LONG n;
        char hex[3];
        static const char hexd[] = "0123456789abcdef";
        hex[2] = 0;

        line("bb.create", mb != NULL);
        memset(got, 0xee, sizeof(got));
        SetLastError(MARK);
        n = GetBitmapBits(mb, 8, got);
        line("bb.get8", n);
        put("bb.bits=");
        for (i = 0; i < 8; i++) {
            hex[0] = hexd[(got[i] >> 4) & 15];
            hex[1] = hexd[got[i] & 15];
            put(hex);
        }
        put("\r\n");
        /* 大きすぎるバッファと小さいバッファと 0 */
        memset(got, 0xee, sizeof(got));
        n = GetBitmapBits(mb, 32, got);
        line("bb.get32", n);
        put("bb.bits32=");
        for (i = 0; i < 12; i++) {
            hex[0] = hexd[(got[i] >> 4) & 15];
            hex[1] = hexd[got[i] & 15];
            put(hex);
        }
        put("\r\n");
        n = GetBitmapBits(mb, 3, got);
        line("bb.get3", n);
        n = GetBitmapBits(mb, 0, got);
        line("bb.get0", n);
        n = GetBitmapBits(mb, -1, got);
        line("bb.getneg", n);
        /* SetBitmapBits で書いて GetPixel で確かめる (MSB が左か) */
        n = SetBitmapBits(mb, 8, set_bits);
        line("bb.set8", n);
        SelectObject(memory, mb);
        line("bb.px0", GetPixel(memory, 0, 0));
        line("bb.px1", GetPixel(memory, 1, 0));
        line("bb.px8", GetPixel(memory, 8, 0));
        line("bb.px15", GetPixel(memory, 15, 0));
        line("bb.px16y1", GetPixel(memory, 0, 1));
        /* 小さい数で書く */
        {
            unsigned char one[1] = {0x18};
            n = SetBitmapBits(mb, 1, one);
            line("bb.set1", n);
        }
        line("bb.px0b", GetPixel(memory, 0, 0));
        line("bb.px3b", GetPixel(memory, 3, 0));
        line("bb.px8b", GetPixel(memory, 8, 0));
        SelectObject(memory, previous);
        DeleteObject(mb);
        /* 幅が 16 の倍数でない白黒: 行の揃え */
        {
            HANDLE nb = CreateBitmap(5, 3, 1, 1, NULL);
            unsigned char nb2[16];
            LONG m;
            memset(nb2, 0xee, sizeof(nb2));
            m = GetBitmapBits(nb, 16, nb2);
            line("bb.narrow", m);
            put("bb.narrowbits=");
            for (i = 0; i < 6; i++) {
                hex[0] = hexd[(nb2[i] >> 4) & 15];
                hex[1] = hexd[nb2[i] & 15];
                put(hex);
            }
            put("\r\n");
            DeleteObject(nb);
        }
        /* NULL ビットマップ */
        n = GetBitmapBits(NULL, 8, got);
        line("bb.null", n);
    }

    DeleteDC(other);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
    put("devbitmap: exit\r\n");
    ExitProcess(42);
}
