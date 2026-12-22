/*
 * 機械のフォント (msgothic.ttc) の文字ごとの送り幅 (gdi32 の GetTextExtentPoint32A)。面と 8 から 32 画素の大きさごとに、送り幅が
 * hmtx の値を大きさに比べた値 (半分は切り上げ) と違う文字を書く: 字の命令 (TrueType の hinting) が送り幅を変える文字。
 *
 * - 比べる元の値は、em の単位の数 (256) と同じ画素の大きさの送り幅。
 * - 違う文字は、差の同じ続く文字をまとめて「最初-最後:画素の数の差」(コードページ 932 の 16 進の番号)。
 * - 文字の組は 0x20 から 0x7E、0xA1 から 0xDF、全角の記号・ひらがな・カタカナ・ギリシャ文字・キリル文字と、漢字の初めの 94 字。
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
    LONG cx;
    LONG cy;
} SIZE;

IMPORT HANDLE WINAPI CreateFontIndirectA(const LOGFONTA *font);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HANDLE dc, LPCSTR text, int length, SIZE *size);

#define UNITS 256
#define SETS 9

/* 文字の組: 先頭バイト (0 なら一バイトの文字) と、最初と最後の後ろのバイト。 */
static const unsigned char SET[SETS][3] = {{0, 0x20, 0x7E}, {0, 0xA1, 0xDF}, {0x81, 0x40, 0xAC}, {0x82, 0x9F, 0xF1}, {0x83, 0x40, 0x96}, {0x83, 0x9F, 0xD6}, {0x84, 0x40, 0x60}, {0x84, 0x70, 0x91}, {0x88, 0x9F, 0xFC}};

static HANDLE memory;
static LONG natural[SETS][256];

/* 論理フォントの名前 name、em が height 画素のフォントを選び、前のフォントを返す。 */
static HANDLE choose(const char *name, int height) {
    static const LOGFONTA EMPTY = {0, 0, 0, 0, 400, 0, 0, 0, 0x80, 4, 0, 0, 0, {0}};
    LOGFONTA font = EMPTY;
    int i;
    for (i = 0; name[i] != 0; i++) {
        font.face[i] = name[i];
    }
    font.height = -height;
    return SelectObject(memory, CreateFontIndirectA(&font));
}

/* 先頭バイト lead と後ろのバイト trail の文字の送り幅。全角の後ろのバイトにならない 0x7F は 0。 */
static LONG width(int lead, int trail) {
    SIZE size = {-1, -1};
    char text[2];
    if (lead != 0 && trail == 0x7F) {
        return 0;
    }
    text[0] = (char)(lead != 0 ? lead : trail);
    text[1] = (char)trail;
    GetTextExtentPoint32A(memory, text, lead != 0 ? 2 : 1, &size);
    return size.cx;
}

/* 続く文字の始めから終わりと差。 */
static void run(int lead, int from, int to, LONG delta) {
    static const char HEX[] = "0123456789abcdef";
    char text[16];
    int at = 0;
    int end;
    if (delta == 0) {
        return;
    }
    text[at++] = ' ';
    for (end = 0; end < 2; end++) {
        int trail = end == 0 ? from : to;
        if (lead != 0) {
            text[at++] = HEX[lead >> 4];
            text[at++] = HEX[lead & 15];
        }
        text[at++] = HEX[trail >> 4];
        text[at++] = HEX[trail & 15];
        text[at++] = end == 0 ? '-' : ':';
    }
    text[at++] = delta < 0 ? '-' : '+';
    text[at++] = (char)('0' + (delta < 0 ? -delta : delta));
    text[at] = 0;
    put(text);
}

static void face(const char *name) {
    HANDLE old = choose(name, UNITS);
    int height;
    int set;
    int trail;
    for (set = 0; set < SETS; set++) {
        for (trail = SET[set][1]; trail <= SET[set][2]; trail++) {
            natural[set][trail] = width(SET[set][0], trail);
        }
    }
    DeleteObject(SelectObject(memory, old));
    for (height = 8; height <= 32; height++) {
        old = choose(name, height);
        put(name);
        put("=");
        put_hex((DWORD)height);
        for (set = 0; set < SETS; set++) {
            int from = SET[set][1];
            LONG last = 0;
            for (trail = SET[set][1]; trail <= SET[set][2]; trail++) {
                LONG delta = width(SET[set][0], trail) - (natural[set][trail] * height + UNITS / 2) / UNITS;
                if (delta != last) {
                    run(SET[set][0], from, trail - 1, last);
                    from = trail;
                    last = delta;
                }
            }
            run(SET[set][0], from, SET[set][2], last);
        }
        put("\r\n");
        DeleteObject(SelectObject(memory, old));
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("kanawidth: start\r\n");
    memory = CreateCompatibleDC(NULL);
    face("MS Gothic");
    face("MS PGothic");
    face("MS UI Gothic");
    put("kanawidth: exit\r\n");
    ExitProcess(42);
}
