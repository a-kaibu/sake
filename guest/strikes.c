/*
 * 機械のフォントの埋め込みビットマップの字 (gdi32 の CreateFontIndirectA・TextOutA・GetTextExtentPoint32A)。MS Gothic は 22 画素までの大きさに
 * 白黒の字の像 (EBLC・EBDT) を持ち、Windows はその大きさでは輪郭でなく像をそのまま置く (体験版 2037 の設定の窓の字は 12 画素)。
 *
 * - size: 大きさごとの、点の並びのハッシュ。面と大きさ、CP932 の先頭バイトごとに 94 字を二行に分けて描き、行の幅も書く。
 *   ascii は 0x20 から 0x7e、kana は半角のカナ 0xa1 から 0xdf (等幅の面だけ)。全角は偶数の大きさだけ (12 画素は全ての先頭バイト、
 *   他は 0x81 から 0x83・0x88・0x98・0xea): 奇数の大きさと可変の幅の
 *   半角のカナは、字の命令 (TrueType の hinting) が送り幅を変える (docs/measured/gdi32.md)。
 * - clear: 背景を塗らない (TRANSPARENT) 描き方の 10 画素の「g|」の点。行の下端の外の点が切れるか。
 * - errors: 12 画素で続けて描いた後の最後のエラー (描く前は 0x5A): 同じ字を二度・別の字・空の文字列。
 * - row: 「あ漢A」を描いた 12 画素の点 (# は文字の色)。
 */
#include "out.h"
#include "user.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char italic;
    unsigned char underline;
    unsigned char strike;
    unsigned char charset;
    unsigned char out_precision;
    unsigned char clip_precision;
    unsigned char quality;
    unsigned char pitch;
    char face[32];
} LOGFONTA;

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image_size;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD used;
    DWORD important;
    DWORD colors[1];
} BITMAPINFO1;

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT BOOL WINAPI TextOutA(HANDLE dc, int x, int y, LPCSTR text, int length);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HANDLE dc, LPCSTR text, int length, SIZE *size);
IMPORT BOOL WINAPI PatBlt(HANDLE dc, int x, int y, int cx, int cy, DWORD rop);
IMPORT int WINAPI SetBkMode(HANDLE dc, int mode);
IMPORT BOOL WINAPI GdiFlush(void);

#define WIDTH 1152
#define HEIGHT 24
#define WHITE 0xFFFFFFu

static DWORD *bits;
static HANDLE memory;

static void clear(void) {
    PatBlt(memory, 0, 0, WIDTH, HEIGHT, 0x00FF0062u);
}

/* 行の範囲と周りの 2 画素の、点の並びの FNV-1a。黒と白の他の色は色ごと混ぜる。 */
static DWORD hash(const SIZE *size) {
    DWORD value = 0x811C9DC5u;
    int x;
    int y;
    GdiFlush();
    for (y = 0; y < size->cy + 2; y++) {
        const DWORD *row = &bits[y * WIDTH];
        for (x = 0; x < size->cx + 4; x++) {
            value = (value ^ (row[x] & WHITE)) * 0x01000193u;
        }
    }
    return value;
}

static void drawn(const char *name, const char *text, int length) {
    SIZE size = {0, 0};
    clear();
    TextOutA(memory, 2, 1, text, length);
    GetTextExtentPoint32A(memory, text, length, &size);
    put(name);
    put_hex(hash(&size));
    put(" ");
    put_hex((DWORD)size.cx);
    put(",");
    put_hex((DWORD)size.cy);
}

static void face(const char *name, const char *english, int height) {
    static const LOGFONTA EMPTY = {0, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, {0}};
    LOGFONTA font = EMPTY;
    HANDLE made;
    HANDLE old;
    char text[96];
    int lead;
    int i;
    for (i = 0; english[i] != 0; i++) {
        font.face[i] = english[i];
    }
    font.height = height;
    made = CreateFontIndirectA(&font);
    old = SelectObject(memory, made);
    put("size ");
    put(name);
    put("=");
    put_hex((DWORD)height);
    for (i = 0; i < 95; i++) {
        text[i] = (char)(0x20 + i);
    }
    drawn("\r\n ascii=", text, 95);
    for (i = 0; i < 63; i++) {
        text[i] = (char)(0xA1 + i);
    }
    if (english[3] == 'G') {
        drawn("\r\n kana=", text, 63);
    }
    for (lead = 0x81; lead <= 0xEA; lead++) {
        int part;
        if ((height & 1) != 0 || (height != 12 && lead > 0x83 && lead != 0x88 && lead != 0x98 && lead != 0xEA) || (lead >= 0x85 && lead <= 0x87) || (lead >= 0xA0 && lead <= 0xDF)) {
            continue;
        }
        put("\r\n lead=");
        put_hex((DWORD)lead);
        for (part = 0; part < 4; part++) {
            int length = 0;
            for (i = 0; i < 47; i++) {
                int trail = 0x40 + part * 47 + i;
                if (trail >= 0x7F) {
                    trail++;
                }
                if (trail <= 0xFC) {
                    text[length++] = (char)lead;
                    text[length++] = (char)trail;
                }
            }
            drawn(" ", text, length);
        }
    }
    put("\r\n");
    if (height == 12) {
        int y;
        clear();
        TextOutA(memory, 2, 1, "\x82\xa0\x8a\xbf\x41", 5);
        GdiFlush();
        for (y = 0; y < 14; y++) {
            char row[40];
            for (i = 0; i < 36; i++) {
                DWORD color = bits[y * WIDTH + i] & WHITE;
                row[i] = color == 0 ? '#' : color == WHITE ? '.' : '?';
            }
            row[36] = 0;
            put(" row ");
            put(row);
            put("\r\n");
        }
    }
    SelectObject(memory, old);
    DeleteObject(made);
}

static void clipped(void) {
    static const LOGFONTA FONT = {10, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, "MS Gothic"};
    HANDLE made = CreateFontIndirectA(&FONT);
    HANDLE old = SelectObject(memory, made);
    int x;
    int y;
    clear();
    line("clear.mode", (DWORD)SetBkMode(memory, 1));
    TextOutA(memory, 2, 1, "g|", 2);
    GdiFlush();
    for (y = 0; y < 14; y++) {
        char row[16];
        for (x = 0; x < 14; x++) {
            row[x] = (bits[y * WIDTH + x] & WHITE) == 0 ? '#' : '.';
        }
        row[14] = 0;
        put(" row ");
        put(row);
        put("\r\n");
    }
    SetBkMode(memory, 2);
    SelectObject(memory, old);
    DeleteObject(made);
}

static void errors(void) {
    static const LOGFONTA FONT = {12, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, "MS Gothic"};
    static const char *const TEXTS[] = {"A", "A", "B", ""};
    HANDLE made = CreateFontIndirectA(&FONT);
    HANDLE old = SelectObject(memory, made);
    int i;
    put("errors=");
    for (i = 0; i < 4; i++) {
        SetLastError(0x5A);
        TextOutA(memory, 2, 1, TEXTS[i], i == 3 ? 0 : 1);
        put_hex(GetLastError());
        put(i == 3 ? "\r\n" : " ");
    }
    SelectObject(memory, old);
    DeleteObject(made);
}

void entry(void) {
    BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
    int height;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("strikes: start\r\n");
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    for (height = 10; height <= 22; height++) {
        face("gothic", "MS Gothic", height);
    }
    face("pgothic", "MS PGothic", 12);
    face("pgothic", "MS PGothic", 16);
    face("uigothic", "MS UI Gothic", 12);
    clipped();
    errors();
    put("strikes: exit\r\n");
    ExitProcess(42);
}
