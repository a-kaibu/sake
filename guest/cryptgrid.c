/*
 * crypt32 の CryptStringToBinaryA に、7 つの部品を 1 つから 4 つまで並べた全ての文字列を読ませる格子。
 *
 * - b<番号>=<文字列> <答え>: BASE64 (1) と BASE64URI (d) と、CRYPT_STRING_STRICT を足した BASE64。
 * - h<番号>=<文字列> <答え>: HEX (4)。
 * - t<番号>=<文字列> <答え>: HEXASCII (5)・HEXADDR (a)・HEXASCIIADDR (b)・HEX_ANY (8)。部品は `0102` `03` ` ` タブ CR LF `.` `-`。
 *
 * 一つの答えは、読めれば `<使った書式>:<バイト>`、読めなければ `-` と書かれたバイト。長さがバイトの数と違えば `#<長さ>`、最後のエラーが
 * 読めて 1234・読めずに 0xd でなければ `!<16 進>` を足す。
 */
#include "cryptrow.h"

IMPORT BOOL WINAPI CryptStringToBinaryA(const char *text, DWORD count, DWORD flags, unsigned char *bytes, DWORD *size, DWORD *skip, DWORD *used);

#define ROOM 32u
#define STRICT 0x20000000u

static const char *const BASE64[7] = {"A", "/", "=", "-", "\n", "!", "g"};
static const char *const HEX[7] = {"0", "a", " ", "g", "-", ",", "\r"};
static const char *const COLUMNS[7] = {"0102", "03", " ", "\t", "\r\n", ".", "-"};

static void answer(const char *text, DWORD format) {
    unsigned char bytes[ROOM];
    DWORD size = ROOM;
    DWORD skip = 0;
    DWORD used = 0;
    DWORD error, written, i;
    BOOL got;
    for (i = 0; i < ROOM; i++) {
        bytes[i] = '#';
    }
    SetLastError(MARK);
    got = CryptStringToBinaryA(text, 0, format, bytes, &size, &skip, &used);
    error = GetLastError();
    for (written = 0; written < ROOM && bytes[written] != '#'; written++) {
    }
    add_text(" ");
    if (got) {
        add_number(used);
        add_text(":");
    } else {
        add_text("-");
    }
    for (i = 0; i < written; i++) {
        add_hex(bytes[i], 2);
    }
    if (size != (got ? written : ROOM)) {
        add_text("#");
        add_number(size);
    }
    if (error != (got ? MARK : 0xDu)) {
        add_text("!");
        add_number(error);
    }
}

static void grid(char mark, const char *const *parts, const DWORD *formats, DWORD count) {
    DWORD size, i, j, total = 7, number = 0;
    for (size = 1; size <= 4; size++) {
        for (i = 0; i < total; i++) {
            char text[20];
            DWORD at = 0;
            DWORD weight = total / 7u;
            for (j = 0; j < size; j++) {
                const char *part = parts[i / weight % 7u];
                while (*part != 0) {
                    text[at++] = *part++;
                }
                weight /= 7u;
            }
            text[at] = 0;
            add(mark);
            add_number(number++);
            add_text("=");
            for (j = 0; j < at; j++) {
                add_unit((unsigned char)text[j]);
            }
            for (j = 0; j < count; j++) {
                answer(text, formats[j]);
            }
            finish();
        }
        total *= 7u;
    }
}

void entry(void) {
    static const DWORD BASE64_FORMATS[] = {1, 0xD, 1 | STRICT};
    static const DWORD HEX_FORMATS[] = {4};
    static const DWORD COLUMN_FORMATS[] = {5, 0xA, 0xB, 8};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptgrid: start\r\n");
    grid('b', BASE64, BASE64_FORMATS, 3);
    grid('h', HEX, HEX_FORMATS, 1);
    grid('t', COLUMNS, COLUMN_FORMATS, 4);
    put("cryptgrid: end\r\n");
    ExitProcess(42);
}
