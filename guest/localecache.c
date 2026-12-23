/*
 * 表に無い地域の名前の、尋ねる順による答えの違い (kernel32 の LocaleNameToLCID)。
 *
 * 一度正しい形と答えた名前は、大文字と小文字、`-` と `_` を区別せずに覚えられ、初めてなら誤りになる `_` の書き方でも正しくなる。
 * どの行も、まだ尋ねていない言語の名前を使う。`+` は番号の無い地域 (0x1000)、`.` は ERROR_INVALID_PARAMETER、`#` は番号のある地域。
 *
 * - `fresh`: 形ごとに、区切りの全ての組 (右端の区切りがビット 0 で、1 が `_`) を初めて尋ねた答え。
 * - `again`: `_` の名前・`-` の名前・`_` の名前・大文字の `_` の名前・国の無い名前を許した `_` の名前の順の答え。
 * - `flags`: 誤りの旗、国の無い名前を許す旗で尋ねた後の `_` の名前。
 * - `known`: 番号のある地域の、初めて尋ねる `_` の名前・`-` の名前・`_` の名前 (番号)。
 * - `many`: 多くの名前を覚えさせた後の、始めと途中と終わりの名前。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT DWORD WINAPI LocaleNameToLCID(const WCHAR *name, DWORD flags);

#define COUNT(list) (sizeof(list) / sizeof((list)[0]))
#define NEUTRAL 0x08000000u

static DWORD used;

/* まだ使っていない三文字の言語。登録のある quc・quz・qps を避けて qa? から qo? と、その後は ya? から。 */
static void language(char *text) {
    DWORD at = used++;
    text[0] = 'q';
    text[1] = (char)('a' + at / 26 % 15);
    text[2] = (char)('a' + at % 26);
    if (at >= 15 * 26) {
        text[0] = 'y';
    }
}

static char mark(const char *text, DWORD flags) {
    WCHAR wide[64];
    DWORD i;
    DWORD id;
    for (i = 0; i == 0 || text[i - 1] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    id = LocaleNameToLCID(wide, flags);
    return id == 0 ? '.' : id == 0x1000 ? '+' : '#';
}

/* 形 `shape` の `*` を言語、`-` を `joins` のビットの区切りにした名前。 */
static DWORD build(char *name, const char *shape, const char *tongue, DWORD joins) {
    DWORD at = 0;
    DWORD joints = 0;
    DWORD seen = 0;
    DWORD i;
    for (i = 0; shape[i] != 0; i++) {
        joints += shape[i] == '-';
    }
    for (i = 0; shape[i] != 0; i++) {
        if (shape[i] == '*') {
            name[at++] = tongue[0];
            name[at++] = tongue[1];
            name[at++] = tongue[2];
        } else if (shape[i] == '-') {
            seen++;
            name[at++] = joins >> (joints - seen) & 1 ? '_' : '-';
        } else {
            name[at++] = shape[i];
        }
    }
    name[at] = 0;
    return joints;
}

static const char *const SHAPES[] = {
    "*-AB", "*-123", "*-Abcd", "*-x-ab", "*-u-abc", "*-AB-posix", "*-AB-ab", "*-AB-1", "*-AB-x", "*-123-abc", "*-Abcd-AB", "*-Abcd-123", "*-Abcd-x-ab", "*-AB-x-ab", "*-AB-abc-def",
    "x-*", "a-*", "x-*-ab", "u-*-ab", "a-*-x", "*-Abcd-AB-abc", "*-Abcd-AB-abc-def", "*-AB-ab-cd-ef", "x-*-ab-cd", "x-ab-*",
};

static void fresh(void) {
    DWORD i;
    for (i = 0; i < COUNT(SHAPES); i++) {
        char row[17];
        char name[64];
        DWORD joints = 1;
        DWORD joins;
        for (joins = 0; joins < 1u << joints; joins++) {
            char tongue[3];
            language(tongue);
            joints = build(name, SHAPES[i], tongue, joins);
            row[joins] = mark(name, 0);
        }
        row[joins] = 0;
        put("fresh [");
        put(SHAPES[i]);
        put("] ");
        put(row);
        put("\r\n");
    }
}

static void upper(char *text) {
    for (; *text != 0; text++) {
        if (*text >= 'a' && *text <= 'z') {
            *text = (char)(*text - 0x20);
        }
    }
}

static void again(void) {
    DWORD i;
    for (i = 0; i < COUNT(SHAPES); i++) {
        char row[6];
        char joined[64];
        char hyphen[64];
        char tongue[3];
        language(tongue);
        build(joined, SHAPES[i], tongue, 0xF);
        build(hyphen, SHAPES[i], tongue, 0);
        row[0] = mark(joined, 0);
        row[1] = mark(hyphen, 0);
        row[2] = mark(joined, 0);
        upper(joined);
        row[3] = mark(joined, 0);
        row[4] = mark(joined, NEUTRAL);
        row[5] = 0;
        put("again [");
        put(SHAPES[i]);
        put("] ");
        put(row);
        put("\r\n");
    }
}

static void flags(void) {
    static const DWORD FLAGS[] = {0, NEUTRAL, 1, 0x80000000u};
    DWORD i;
    for (i = 0; i < COUNT(FLAGS); i++) {
        char row[4];
        char joined[64];
        char hyphen[64];
        char tongue[3];
        language(tongue);
        build(joined, "*-AB-posix", tongue, 3);
        build(hyphen, "*-AB-posix", tongue, 0);
        row[0] = mark(joined, FLAGS[i]);
        row[1] = mark(hyphen, FLAGS[i]);
        row[2] = mark(joined, 0);
        row[3] = 0;
        put("flags=");
        put_hex(FLAGS[i]);
        put(" ");
        put(row);
        put("\r\n");
    }
}

static DWORD id_of(const char *text) {
    WCHAR wide[64];
    DWORD i;
    for (i = 0; i == 0 || text[i - 1] != 0; i++) {
        wide[i] = (unsigned char)text[i];
    }
    return LocaleNameToLCID(wide, 0);
}

static void known(void) {
    static const char *const JOINED[] = {"it_IT", "fr_ca", "PT_BR", "zh_Hans_HK", "sr-Latn_RS", "uz_Cyrl-UZ", "az_Latn", "de_DE_phoneb", "hu-HU-technl", "ka-GE_modern", "es_ES-tradnl", "x_IV_mathan"};
    static const char *const HYPHEN[] = {"it-IT", "fr-CA", "pt-BR", "zh-Hans-HK", "sr-Latn-RS", "uz-Cyrl-UZ", "az-Latn", "de-DE_phoneb", "hu-HU_technl", "ka-GE_modern", "es-ES_tradnl", "x-IV_mathan"};
    DWORD i;
    for (i = 0; i < COUNT(JOINED); i++) {
        put("known [");
        put(JOINED[i]);
        put("]=");
        put_hex(id_of(JOINED[i]));
        put(" ");
        put_hex(id_of(HYPHEN[i]));
        put(" ");
        put_hex(id_of(JOINED[i]));
        put("\r\n");
    }
}

static void numbered(char *name, DWORD index, char join) {
    DWORD i;
    name[0] = 'q';
    name[1] = 'q';
    name[2] = join;
    name[3] = 'A';
    name[4] = 'B';
    name[5] = join;
    for (i = 0; i < 4; i++) {
        name[6 + i] = (char)('a' + (index >> (4 * (3 - i)) & 15));
    }
    name[10] = 0;
}

static void many(void) {
    static const DWORD COUNTS[] = {1, 16, 64, 128, 256, 512, 1024, 2048, 4096};
    char name[64];
    DWORD done = 0;
    DWORD i;
    for (i = 0; i < COUNT(COUNTS); i++) {
        DWORD kept = 0;
        DWORD k;
        for (; done < COUNTS[i]; done++) {
            numbered(name, done, '-');
            mark(name, 0);
        }
        for (k = 0; k < done; k++) {
            numbered(name, k, '_');
            kept += mark(name, 0) == '+';
        }
        put("many=");
        put_hex(done);
        put(" kept=");
        put_hex(kept);
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("localecache: start\r\n");
    fresh();
    again();
    flags();
    known();
    many();
    put("localecache: end\r\n");
    ExitProcess(42);
}
