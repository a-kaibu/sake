/*
 * C のランタイムの縦断シナリオ (msvcrt.dll): メモリと文字列の関数の返す値 (比べた結果の値そのもの、
 * 返す指し先の位置)、"C" のロケールの文字の種類と大文字・小文字の変換を -1 から 255 の全ての値で、
 * 確保 (0 バイト、揃え、0 で埋めること、広げても中身が残ること、0 への縮め、大きすぎる要求、
 * 確保と解放を交えた多くの塊の中身) を書く。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

static void signed_line(const char *name, int value) {
    line(name, (DWORD)value);
}

/* 指し先の、元の列の先頭からの位置 (NULL なら 0xFFFFFFFF)。 */
static void at_line(const char *name, const void *found, const void *base) {
    line(name, found == NULL ? 0xFFFFFFFFu : (DWORD)((const char *)found - (const char *)base));
}

static void strings(void) {
    char buffer[32];
    char text[] = "abcabc";
    char *copy;
    int i;
    signed_line("strlen.empty", (int)strlen(""));
    signed_line("strlen.word", (int)strlen("sake"));
    signed_line("strcmp.equal", strcmp("abc", "abc"));
    signed_line("strcmp.less", strcmp("abc", "abd"));
    signed_line("strcmp.greater", strcmp("abd", "abc"));
    signed_line("strcmp.prefix", strcmp("ab", "abc"));
    signed_line("strcmp.high", strcmp("\x80", "\x7f"));
    signed_line("strcmp.far", strcmp("a", "z"));
    signed_line("strncmp.within", strncmp("abcx", "abcy", 3));
    signed_line("strncmp.differs", strncmp("abcx", "abcy", 4));
    signed_line("strncmp.far", strncmp("a", "z", 1));
    signed_line("strncmp.zero", strncmp("a", "b", 0));
    signed_line("strncmp.high", strncmp("\x80", "\x01", 1));
    signed_line("memcmp.equal", memcmp("abc", "abc", 3));
    signed_line("memcmp.less", memcmp("ab\x01", "ab\x02", 3));
    signed_line("memcmp.far", memcmp("a", "z", 1));
    signed_line("memcmp.high", memcmp("\x80", "\x01", 1));
    signed_line("stricmp.equal", _stricmp("SaKe", "sAkE"));
    signed_line("stricmp.less", _stricmp("ABC", "abd"));
    signed_line("stricmp.bracket", _stricmp("a", "["));
    signed_line("stricmp.prefix", _stricmp("ab", "ABC"));
    signed_line("stricmp.high", _stricmp("\xE0", "\x01"));
    at_line("strchr.found", strchr(text, 'c'), text);
    at_line("strchr.terminator", strchr(text, 0), text);
    at_line("strchr.missing", strchr(text, 'z'), text);
    at_line("strchr.wide_value", strchr(text, 0x162), text);
    at_line("strrchr.found", strrchr(text, 'b'), text);
    at_line("strrchr.terminator", strrchr(text, 0), text);
    at_line("strrchr.missing", strrchr(text, 'z'), text);
    at_line("strstr.found", strstr(text, "ca"), text);
    at_line("strstr.empty", strstr(text, ""), text);
    at_line("strstr.missing", strstr(text, "cb"), text);
    at_line("memchr.found", memchr(text, 'c', 6), text);
    at_line("memchr.short", memchr(text, 'c', 2), text);
    at_line("memchr.wide_value", memchr(text, 0x163, 6), text);
    memset(buffer, 0x1FF & 0x7F, sizeof(buffer));
    strncpy(buffer, "ab", 5);
    line("strncpy.padded", (DWORD)(buffer[0] | buffer[1] << 8 | buffer[2] << 16 | buffer[4] << 24));
    line("strncpy.after", (DWORD)(unsigned char)buffer[5]);
    strncpy(buffer, "abcdef", 3);
    line("strncpy.cut", (DWORD)(unsigned char)buffer[3]);
    strcpy(buffer, "sa");
    strcat(buffer, "ke");
    signed_line("strcat.length", (int)strlen(buffer));
    signed_line("strcat.compare", strcmp(buffer, "sake"));
    memset(buffer, 0x161, 4);
    line("memset.low_byte", (DWORD)(unsigned char)buffer[0]);
    for (i = 0; i < 10; i++) {
        buffer[i] = (char)('0' + i);
    }
    memmove(buffer + 2, buffer, 6);
    signed_line("memmove.forward", memcmp(buffer, "01012345", 8));
    memmove(buffer, buffer + 3, 5);
    signed_line("memmove.backward", memcmp(buffer, "12345", 5));
    memcpy(buffer, "copy", 5);
    signed_line("memcpy.copied", strcmp(buffer, "copy"));
    strcpy(buffer, "duplicate");
    copy = _strdup(buffer);
    signed_line("strdup.compare", strcmp(copy, buffer));
    line("strdup.distinct", (DWORD)(copy != buffer));
    free(copy);
}

static void characters(void) {
    DWORD lower = 0, upper = 0, space = 0, hex = 0;
    int c;
    for (c = -1; c <= 255; c++) {
        lower = lower * 31u + (DWORD)tolower(c);
        upper = upper * 31u + (DWORD)toupper(c);
        space = space * 31u + (DWORD)isspace(c);
        hex = hex * 31u + (DWORD)isxdigit(c);
    }
    line("ctype.tolower", lower);
    line("ctype.toupper", upper);
    line("ctype.isspace", space);
    line("ctype.isxdigit", hex);
    signed_line("ctype.isspace.tab", isspace('\t'));
    signed_line("ctype.isspace.space", isspace(' '));
    signed_line("ctype.isspace.letter", isspace('a'));
    signed_line("ctype.isxdigit.digit", isxdigit('7'));
    signed_line("ctype.isxdigit.upper", isxdigit('F'));
    signed_line("ctype.isxdigit.letter", isxdigit('g'));
    signed_line("ctype.tolower.eof", tolower(-1));
    signed_line("ctype.toupper.high", toupper(0xE0));
    signed_line("ctype.toupper.wide", toupper(0x161));
    signed_line("ctype.tolower.wide", tolower(0x141));
}

static DWORD seed = 7u;

static DWORD next_random(void) {
    seed = seed * 1103515245u + 12345u;
    return seed >> 8;
}

#define SLOTS 64

static void allocation(void) {
    unsigned char *slots[SLOTS];
    DWORD sizes[SLOTS];
    DWORD misaligned = 0, failed = 0, damaged = 0;
    unsigned char *p;
    unsigned char *grown;
    int i, round;
    p = (unsigned char *)malloc(0);
    line("malloc.zero", (DWORD)(p != NULL));
    free(p);
    free(NULL);
    p = (unsigned char *)calloc(100, 3);
    for (i = 0; i < 300; i++) {
        damaged |= p[i];
    }
    line("calloc.zeroed", damaged);
    for (i = 0; i < 300; i++) {
        p[i] = (unsigned char)i;
    }
    grown = (unsigned char *)realloc(p, 5000);
    damaged = 0;
    for (i = 0; i < 300; i++) {
        damaged |= (DWORD)(grown[i] != (unsigned char)i);
    }
    line("realloc.kept", (DWORD)(damaged == 0));
    line("realloc.zero", (DWORD)(realloc(grown, 0) == NULL));
    p = (unsigned char *)realloc(NULL, 16);
    line("realloc.null", (DWORD)(p != NULL));
    free(p);
    line("calloc.overflow", (DWORD)(calloc(0x10000u, 0x10001u) == NULL));
    line("malloc.huge", (DWORD)(malloc(0xFFFFFFF0u) == NULL));
    for (i = 0; i < SLOTS; i++) {
        slots[i] = NULL;
        sizes[i] = 0;
    }
    damaged = 0;
    for (round = 0; round < 600; round++) {
        int slot = (int)(next_random() % SLOTS);
        if (slots[slot] != NULL) {
            DWORD k;
            for (k = 0; k < sizes[slot]; k++) {
                damaged |= (DWORD)(slots[slot][k] != (unsigned char)(slot + k));
            }
            free(slots[slot]);
            slots[slot] = NULL;
        } else {
            DWORD size = next_random() % 1500u + 1u;
            DWORD k;
            slots[slot] = (unsigned char *)malloc(size);
            if (slots[slot] == NULL) {
                failed++;
                continue;
            }
            misaligned |= (DWORD)slots[slot] & 7u;
            sizes[slot] = size;
            for (k = 0; k < size; k++) {
                slots[slot][k] = (unsigned char)(slot + k);
            }
        }
    }
    for (i = 0; i < SLOTS; i++) {
        free(slots[i]);
    }
    line("malloc.misaligned", misaligned);
    line("malloc.failed", failed);
    line("malloc.damaged", damaged);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crt: start\r\n");
    strings();
    characters();
    allocation();
    put("crt: done\r\n");
    ExitProcess(42);
}
