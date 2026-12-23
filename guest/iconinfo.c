/*
 * カーソルの熱点と面を写し取る縦断シナリオ (user32 の GetIconInfo)。体験版 9ecf (Delphi の TApplication) は、説明の小窓を今のカーソルの下に
 * 出すために、GetIconInfo(GetCursor()) の hbmMask を GetDIBits で読み、下の空いた行を数える。
 *
 * - CreateCursor の白黒のカーソル、ファイルから読んだ 1 ビットと 4 ビットのカーソル、システムの矢印 (IDC_ARROW):
 *   答え、最後のエラー、ICONINFO の欄、二つのビットマップの BITMAP の欄、面の中身 (AND の面は 1 ビット、色の面は 32 ビットで読む)。
 *   矢印の色の面は Windows の絵なので、BITMAP の欄だけを書く。
 * - 二度呼んだときのビットマップのハンドルが別か、消せるか、片方を書き換えてもカーソルが変わらないか。
 * - 壊したカーソル、NULL、でたらめな値: 答え、最後のエラー、ICONINFO に書くか。
 *
 * ハンドルの数値は書かず、NULL かどうかと同じかどうかだけを書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "gdi.h"

typedef struct {
    BOOL icon;
    DWORD x;
    DWORD y;
    HGDIOBJ mask;
    HGDIOBJ color;
} ICONINFO;

IMPORT BOOL WINAPI GetIconInfo(HANDLE icon, ICONINFO *info);
IMPORT HANDLE WINAPI CreateCursor(HINSTANCE instance, int x, int y, int width, int height, const void *and, const void *xor);
IMPORT HANDLE WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadCursorFromFileA(LPCSTR name);
IMPORT BOOL WINAPI DestroyCursor(HANDLE cursor);
IMPORT int WINAPI GetDIBits(HDC dc, HGDIOBJ bitmap, UINT start, UINT lines, void *bits, void *info, UINT usage);
IMPORT LONG WINAPI SetBitmapBits(HGDIOBJ bitmap, DWORD size, const void *bits);

#define MARK 1234u
#define PATH "sake_iconinfo.cur"
#define UNTOUCHED 0xEEEEEEEEu

static unsigned char bytes[0x400];
static unsigned char pixels[64 * 64 * 4];
static HDC dc;

static void word(DWORD at, DWORD value) {
    bytes[at] = (unsigned char)value;
    bytes[at + 1] = (unsigned char)(value >> 8);
}

static void dword(DWORD at, DWORD value) {
    word(at, value);
    word(at + 2, value >> 16);
}

/* 32x32 の .cur の中身 (熱点 (3, 5)、guest/curfile.c と同じ形で、AND の面にも模様を入れたもの)。 */
static DWORD build(DWORD bits) {
    DWORD colors = 1u << bits;
    DWORD plane = 32 * 4 * bits;
    DWORD i;
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = 0;
    }
    word(2, 2);
    word(4, 1);
    bytes[6] = 32;
    bytes[7] = 32;
    bytes[8] = bits == 1 ? 2 : 16;
    word(10, 3);
    word(12, 5);
    dword(14, 40 + colors * 4 + plane + 32 * 4);
    dword(18, 22);
    dword(22, 40);
    dword(26, 32);
    dword(30, 64);
    word(34, 1);
    word(36, bits);
    dword(42, plane + 32 * 4);
    for (i = 0; i < colors; i++) {
        dword(62 + i * 4, bits == 1 ? (i ? 0xFFFFFFu : 0) : i * 0x010F11u);
    }
    for (i = 0; i < plane; i++) {
        bytes[62 + colors * 4 + i] = (unsigned char)(i * 7);
    }
    for (i = 0; i < 32 * 4; i++) {
        bytes[62 + colors * 4 + plane + i] = (unsigned char)(i * 11);
    }
    return 22 + 40 + colors * 4 + plane + 32 * 4;
}

static HANDLE from_file(DWORD bits) {
    DWORD written = 0;
    DWORD len = build(bits);
    HANDLE cursor;
    HANDLE file = CreateFileA(PATH, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x100, NULL);
    WriteFile(file, bytes, len, &written, NULL);
    CloseHandle(file);
    cursor = LoadCursorFromFileA(PATH);
    DeleteFileA(PATH);
    return cursor;
}

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

/* ビットマップ `bitmap` の BITMAP の欄。無ければ幅 0。 */
static BITMAP shape_of(const char *name, HGDIOBJ bitmap) {
    BITMAP shape;
    shape.width = 0;
    put(name);
    if (bitmap == NULL) {
        put(" none\r\n");
        return shape;
    }
    field(" size=", (DWORD)GetObjectA(bitmap, sizeof shape, &shape));
    field(" type=", (DWORD)shape.type);
    field(" width=", (DWORD)shape.width);
    field(" height=", (DWORD)shape.height);
    field(" stride=", (DWORD)shape.width_bytes);
    field(" planes=", shape.planes);
    field(" bits=", shape.bits_pixel);
    field(" mapped=", shape.bits != NULL);
    put("\r\n");
    return shape;
}

/* ビットマップ `bitmap` の BITMAP の欄と、`bits` ビットの上からの行で読んだ中身。 */
static void plane(const char *name, HGDIOBJ bitmap, WORD bits) {
    BITMAP shape = shape_of(name, bitmap);
    BITMAPINFO256 info;
    DWORD stride;
    int row;
    int lines;
    DWORD i;
    if (shape.width == 0) {
        return;
    }
    for (i = 0; i < sizeof info; i++) {
        ((unsigned char *)&info)[i] = 0;
    }
    info.header.size = sizeof info.header;
    info.header.width = shape.width;
    info.header.height = -shape.height;
    info.header.planes = 1;
    info.header.bit_count = bits;
    stride = ((DWORD)shape.width * bits + 31) / 32 * 4;
    lines = GetDIBits(dc, bitmap, 0, (UINT)shape.height, pixels, &info, DIB_RGB_COLORS);
    field("  lines=", (DWORD)lines);
    if (bits == 1) {
        field(" zero=", *(DWORD *)&info.colors[0]);
        field(" one=", *(DWORD *)&info.colors[1]);
    }
    put("\r\n");
    for (row = 0; row < lines; row++) {
        /* 32 ビットの行は、初めの四つの画素と、行の全ての語の混ぜた値。 */
        const DWORD *line = (const DWORD *)(pixels + (DWORD)row * stride);
        DWORD mixed = 0;
        put("  ");
        for (i = 0; i < stride / 4; i++) {
            mixed = mixed * 31 + line[i];
            if (i < 4) {
                put(" ");
                put_hex(line[i]);
            }
        }
        if (stride > 16) {
            field(" row=", mixed);
        }
        put("\r\n");
    }
}

static void ask(const char *name, HANDLE cursor, ICONINFO *info) {
    BOOL answer;
    DWORD error;
    info->icon = (BOOL)UNTOUCHED;
    info->x = info->y = UNTOUCHED;
    info->mask = info->color = (HGDIOBJ)UNTOUCHED;
    SetLastError(MARK);
    answer = GetIconInfo(cursor, info);
    error = GetLastError();
    put(name);
    field(": answer=", (DWORD)answer);
    field(" error=", error);
    field(" icon=", (DWORD)info->icon);
    field(" x=", info->x);
    field(" y=", info->y);
    put(info->mask == (HGDIOBJ)UNTOUCHED ? " mask=untouched" : info->mask == NULL ? " mask=null" : " mask=made");
    put(info->color == (HGDIOBJ)UNTOUCHED ? " color=untouched" : info->color == NULL ? " color=null" : " color=made");
    put("\r\n");
}

static void whole(const char *name, HANDLE cursor) {
    ICONINFO info;
    ask(name, cursor, &info);
    plane(" mask", info.mask, 1);
    plane(" color", info.color, 32);
    DeleteObject(info.mask);
    DeleteObject(info.color);
}

void entry(void) {
    static unsigned char and[8];
    static unsigned char xor[8];
    static unsigned char large_and[128];
    static unsigned char large_xor[128];
    static const unsigned char blank[32];
    ICONINFO first;
    ICONINFO second;
    HANDLE small;
    HANDLE large;
    HANDLE colored;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("iconinfo: start\r\n");
    dc = CreateCompatibleDC(NULL);
    for (i = 0; i < 8; i++) {
        and[i] = (unsigned char)(0x11 * i + 1);
        xor[i] = (unsigned char)(0xF0 - i);
    }
    for (i = 0; i < 128; i++) {
        large_and[i] = (unsigned char)(i * 5 + 1);
        large_xor[i] = (unsigned char)(i * 3);
    }
    small = CreateCursor(NULL, 1, 2, 16, 4, and, xor);
    whole("small", small);
    large = CreateCursor(NULL, 7, 9, 32, 32, large_and, large_xor);
    whole("large", large);
    whole("file.mono", from_file(1));
    colored = from_file(4);
    whole("file.color", colored);
    /* 二度呼ぶと、別のビットマップ。 */
    ask("twice.first", large, &first);
    ask("twice.second", large, &second);
    line("twice.same", first.mask == second.mask);
    line("twice.write", (DWORD)SetBitmapBits(first.mask, sizeof blank, blank));
    line("twice.delete", (DWORD)DeleteObject(first.mask));
    line("twice.delete.again", (DWORD)DeleteObject(first.mask));
    line("twice.delete.second", (DWORD)DeleteObject(second.mask));
    whole("twice.after", large);
    /* 使えないハンドル。 */
    DestroyCursor(small);
    ask("destroyed", small, &first);
    ask("null", NULL, &first);
    ask("bogus", (HANDLE)0x00FEDCBAu, &first);
    /* システムの矢印。 */
    ask("arrow", LoadCursorA(NULL, (LPCSTR)32512), &first);
    plane(" mask", first.mask, 1);
    shape_of(" color", first.color);
    line("arrow.delete.mask", (DWORD)DeleteObject(first.mask));
    line("arrow.delete.color", (DWORD)DeleteObject(first.color));
    put("iconinfo: exit\r\n");
    ExitProcess(42);
}
