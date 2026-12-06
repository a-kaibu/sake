/*
 * OEM の文字と ANSI の文字の変換の縦断シナリオ (user32 の OemToCharA・CharToOemA・OemToCharBuffA・CharToOemBuffA)。
 * 吉里吉里2 (Delphi の System の初期化) は実行ファイルのパスを OemToCharA で同じ場所へ写す。
 *
 * - OemToCharA と CharToOemA で 0x01 から 0xFF の各バイトを一つずつ写した結果 (16 バイトずつの行)。CI の Windows は
 *   ANSI が 1252、OEM が 437。
 * - 答え・最後のエラー: 同じ場所、空の文字列、NULL の元、NULL の先、両方 NULL、元と先の重なり (一つずれ)。
 * - Buff の形: 長さ 0・3・終わりの 0 を越える長さ (0 の後ろも写すか)。
 *
 * 各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT BOOL WINAPI OemToCharA(const char *from, char *to);
IMPORT BOOL WINAPI CharToOemA(const char *from, char *to);
IMPORT BOOL WINAPI OemToCharBuffA(const char *from, char *to, DWORD length);
IMPORT BOOL WINAPI CharToOemBuffA(const char *from, char *to, DWORD length);

#define MARK 1234u

typedef BOOL(WINAPI *CONVERT)(const char *, char *);
typedef BOOL(WINAPI *CONVERT_BUFF)(const char *, char *, DWORD);

static char source[16];
static char target[16];

static void table(const char *name, CONVERT convert) {
    unsigned row;
    unsigned column;
    for (row = 0; row < 16; row++) {
        DWORD words[4] = {0, 0, 0, 0};
        for (column = 0; column < 16; column++) {
            unsigned byte = row * 16 + column;
            source[0] = (char)byte;
            source[1] = 0;
            target[0] = (char)0xEE;
            target[1] = (char)0xEE;
            if (byte != 0) {
                convert(source, target);
            } else {
                target[0] = 0;
            }
            words[column / 4] |= (DWORD)(unsigned char)target[0] << (8 * (column % 4));
        }
        put(name);
        put(".");
        put_hex(row * 16);
        put(":");
        for (column = 0; column < 4; column++) {
            put(" ");
            put_hex(words[column]);
        }
        put("\r\n");
    }
}

static void answer(const char *name, BOOL got) {
    put(name);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put(" to=");
    put_hex((DWORD)(unsigned char)target[0] | (DWORD)(unsigned char)target[1] << 8 | (DWORD)(unsigned char)target[2] << 16 |
            (DWORD)(unsigned char)target[3] << 24);
    put("\r\n");
}

static void reset(void) {
    int i;
    for (i = 0; i < 16; i++) {
        source[i] = (char)(0x80 + i);
        target[i] = (char)0xEE;
    }
    source[4] = 0;
    SetLastError(MARK);
}

static void calls(const char *name, CONVERT convert) {
    char text[40];
    int i = 0;
    int j;
    const char *cases[] = {".same", ".empty", ".null_from", ".null_to", ".null_both", ".overlap"};
    for (j = 0; j < 6; j++) {
        const char *suffix = cases[j];
        int k;
        BOOL got;
        i = 0;
        for (k = 0; name[k] != 0; k++) {
            text[i++] = name[k];
        }
        for (k = 0; suffix[k] != 0; k++) {
            text[i++] = suffix[k];
        }
        text[i] = 0;
        reset();
        switch (j) {
        case 0:
            got = convert(source, source);
            target[0] = source[0];
            target[1] = source[1];
            target[2] = source[2];
            target[3] = source[3];
            break;
        case 1:
            source[0] = 0;
            got = convert(source, target);
            break;
        case 2:
            got = convert(NULL, target);
            break;
        case 3:
            got = convert(source, NULL);
            break;
        case 4:
            got = convert(NULL, NULL);
            break;
        default:
            got = convert(source, source + 1);
            target[0] = source[0];
            target[1] = source[1];
            target[2] = source[2];
            target[3] = source[3];
            break;
        }
        answer(text, got);
    }
}

static void buff(const char *name, CONVERT_BUFF convert, DWORD length) {
    BOOL got;
    reset();
    source[1] = 0;
    got = convert(source, target, length);
    answer(name, got);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    table("oem", OemToCharA);
    table("char", CharToOemA);
    buff("oembuff.0", OemToCharBuffA, 0);
    buff("oembuff.3", OemToCharBuffA, 3);
    buff("charbuff.0", CharToOemBuffA, 0);
    buff("charbuff.3", CharToOemBuffA, 3);
    calls("oem", OemToCharA);
    calls("char", CharToOemA);
    ExitProcess(42);
}
