/*
 * 書体の列挙 EnumFontsA (gdi32) を、同じ PC の EnumFontFamiliesA と比べるゲスト (体験版 c02c の Inno Setup の
 * 子 trial.tmp は EnumFontsA(画面の DC, NULL, 呼び戻し, lParam) で書体の名前を集める)。
 *
 * 各々の場合 (名前 NULL・"Arial"・"ARIAL"・""・無い名前、メモリ DC と画面の DC) で、同じ引数の EnumFontFamiliesA と
 * EnumFontsA の呼び戻しの引数 (FontType、LOGFONTA の 60 バイト、TEXTMETRICA の 56 バイトと TrueType なら
 * NEWTEXTMETRICA の残りの 16 バイト、lParam が渡した値か) を貯め、EnumFontsA の各々の呼び出しが
 * EnumFontFamiliesA の何番目の呼び出しと同じかを、続く番号の並びにまとめて書く (map=EnumFontsA の初め..終わり->家族の初め)。
 * 同じものが無ければ、その呼び出しの引数を書く (new=)。行の終わりに両方の答えと最後のエラーと呼んだ数を書く。
 * 止め方 (1 回目と 3 回目で 0) と、呼び戻しが 5 を返すときの答えも書く。
 *
 * 書体名の NUL より後ろと TEXTMETRICA の詰め物は、Windows が実行ごとに違う中身を残すので 0 にして比べる。
 *
 * 各列挙の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;
typedef void *HDC;

typedef int(CALLBACK *FONTENUMPROCA)(const BYTE *, const BYTE *, DWORD, LPARAM);

IMPORT int WINAPI EnumFontFamiliesA(HANDLE dc, LPCSTR family, FONTENUMPROCA proc, LPARAM data);
IMPORT int WINAPI EnumFontsA(HANDLE dc, LPCSTR face, FONTENUMPROCA proc, LPARAM data);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define MARK 1234u
#define TRUETYPE_FONTTYPE 4u
#define LOGFONT_LEN 60
#define METRIC_LEN 56
#define METRIC_FILLED 53
#define FACE_AT 28
#define NEW_METRIC_LEN 72
#define RECORD_LEN (4 + LOGFONT_LEN + NEW_METRIC_LEN)
#define MOST 1200
#define DATA 0x5A5A1234

typedef struct {
    BYTE bytes[RECORD_LEN];
} Record;

static Record families[MOST];
static Record fonts[MOST];
static Record *into;
static int count;
static int stop_after;
static int answer_with;

static int CALLBACK keep(const BYTE *font, const BYTE *metric, DWORD type, LPARAM data) {
    int i;
    int metric_len = (type & TRUETYPE_FONTTYPE) ? NEW_METRIC_LEN : METRIC_LEN;
    if (count < MOST) {
        BYTE *at = into[count].bytes;
        DWORD tagged = type | (data == DATA ? 0x100u : 0u);
        for (i = 0; i < RECORD_LEN; i++) {
            at[i] = 0;
        }
        at[0] = (BYTE)tagged;
        at[1] = (BYTE)(tagged >> 8);
        at[2] = (BYTE)(tagged >> 16);
        at[3] = (BYTE)(tagged >> 24);
        for (i = 0; i < FACE_AT; i++) {
            at[4 + i] = font[i];
        }
        /* 書体名の NUL より後ろは Windows が前の中身を残す (実行ごとに違う) ので 0 のまま比べる。 */
        for (i = FACE_AT; i < LOGFONT_LEN && font[i] != 0; i++) {
            at[4 + i] = font[i];
        }
        for (; i < LOGFONT_LEN; i++) {
            at[4 + i] = 0;
        }
        for (i = 0; i < metric_len; i++) {
            at[4 + LOGFONT_LEN + i] = metric[i];
        }
        /* TEXTMETRICA の終わりの詰め物 (53..55 バイト目) も 0 で比べる。 */
        for (i = METRIC_FILLED; i < METRIC_LEN; i++) {
            at[4 + LOGFONT_LEN + i] = 0;
        }
    }
    count++;
    return count == stop_after ? 0 : answer_with;
}

static int same(const Record *a, const Record *b) {
    int i;
    for (i = 0; i < RECORD_LEN; i++) {
        if (a->bytes[i] != b->bytes[i]) {
            return 0;
        }
    }
    return 1;
}

static void dump(const Record *r) {
    int i;
    put(" type=");
    put_hex((DWORD)r->bytes[0] | ((DWORD)r->bytes[1] << 8) | ((DWORD)r->bytes[2] << 16) | ((DWORD)r->bytes[3] << 24));
    put(" bytes=");
    for (i = 4; i < RECORD_LEN; i += 4) {
        put_hex((DWORD)r->bytes[i] | ((DWORD)r->bytes[i + 1] << 8) | ((DWORD)r->bytes[i + 2] << 16) | ((DWORD)r->bytes[i + 3] << 24));
        put(",");
    }
}

/* 家族の列挙の中で `from` から探し、無ければ初めから探す。 */
static int find(const Record *r, int family_count, int from) {
    int j;
    for (j = from; j < family_count; j++) {
        if (same(r, &families[j])) {
            return j;
        }
    }
    for (j = 0; j < from && j < family_count; j++) {
        if (same(r, &families[j])) {
            return j;
        }
    }
    return -1;
}

static void compare(const char *name, HANDLE dc, const char *face) {
    int family_result, font_result, family_count, font_count, error, i;
    int run_start = -1, run_family = -1, previous = -1;
    into = families;
    count = 0;
    stop_after = -1;
    answer_with = 1;
    SetLastError(MARK);
    family_result = EnumFontFamiliesA(dc, face, keep, DATA);
    family_count = count;
    into = fonts;
    count = 0;
    SetLastError(MARK);
    font_result = EnumFontsA(dc, face, keep, DATA);
    error = (int)GetLastError();
    font_count = count;
    for (i = 0; i < font_count && i < MOST; i++) {
        int j = find(&fonts[i], family_count < MOST ? family_count : MOST, previous + 1);
        if (j >= 0 && run_start >= 0 && j == previous + 1) {
            previous = j;
            continue;
        }
        if (run_start >= 0) {
            put(name);
            put(".map=");
            put_hex((DWORD)run_start);
            put("..");
            put_hex((DWORD)(i - 1));
            put("->");
            put_hex((DWORD)run_family);
            put("\r\n");
            run_start = -1;
        }
        if (j >= 0) {
            run_start = i;
            run_family = j;
            previous = j;
        } else {
            put(name);
            put(".new=");
            put_hex((DWORD)i);
            dump(&fonts[i]);
            put("\r\n");
        }
    }
    if (run_start >= 0) {
        put(name);
        put(".map=");
        put_hex((DWORD)run_start);
        put("..");
        put_hex((DWORD)(font_count - 1));
        put("->");
        put_hex((DWORD)run_family);
        put("\r\n");
    }
    put(name);
    put("=");
    put_hex((DWORD)font_result);
    put(" error=");
    put_hex((DWORD)error);
    put(" calls=");
    put_hex((DWORD)font_count);
    put(" families=");
    put_hex((DWORD)family_result);
    put(" family_calls=");
    put_hex((DWORD)family_count);
    put("\r\n");
}

static void answers(const char *name, HANDLE dc, const char *face, int stop, int answer) {
    int result;
    into = fonts;
    count = 0;
    stop_after = stop;
    answer_with = answer;
    SetLastError(MARK);
    result = EnumFontsA(dc, face, keep, DATA);
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(GetLastError());
    put(" calls=");
    put_hex((DWORD)count);
    put("\r\n");
}

void entry(void) {
    HANDLE memory;
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontsa: start\r\n");
    memory = CreateCompatibleDC(NULL);
    screen = GetDC(NULL);
    compare("all", memory, NULL);
    compare("screen", screen, NULL);
    compare("empty", memory, "");
    compare("arial", memory, "Arial");
    compare("upper", memory, "ARIAL");
    compare("missing", memory, "No Such Font");
    answers("stop.first", memory, NULL, 1, 1);
    answers("stop.third", memory, NULL, 3, 1);
    answers("answer.five", memory, "Arial", -1, 5);
    ReleaseDC(NULL, screen);
    DeleteDC(memory);
    put("fontsa: exit\r\n");
    ExitProcess(42);
}
