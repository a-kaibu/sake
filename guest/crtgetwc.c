/*
 * msvcrt.dll の fgetwc・getwc・fputwc・putwc。
 *
 * 読みの行は、WEOF までの単位を並べ、後ろに `e` (feof)・`r` (ferror)・`t=` (ftell) を付ける。書きの行は、返した値を並べ、
 * 閉じた後のファイルのバイトを `:` の後に書く。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

typedef unsigned short WCHAR;

IMPORT WCHAR fgetwc(FILE *stream);
IMPORT WCHAR getwc(FILE *stream);
IMPORT WCHAR fputwc(WCHAR unit, FILE *stream);
IMPORT WCHAR putwc(WCHAR unit, FILE *stream);
IMPORT int setvbuf(FILE *stream, char *buffer, int mode, size_t size);
IMPORT int ungetc(int c, FILE *stream);
IMPORT long ftell(FILE *stream);
IMPORT int feof(FILE *stream);
IMPORT int ferror(FILE *stream);
IMPORT int fgetc(FILE *stream);
IMPORT int fputc(int c, FILE *stream);
IMPORT size_t fread(void *to, size_t size, size_t count, FILE *stream);
IMPORT size_t fwrite(const void *from, size_t size, size_t count, FILE *stream);
IMPORT int fseek(FILE *stream, long offset, int whence);

#define NAME "crtgetwc.tmp"

static void make(const char *bytes, int length) {
    FILE *file = fopen(NAME, "wb");
    fwrite(bytes, 1, length, file);
    fclose(file);
}

static void state(FILE *file) {
    if (feof(file)) {
        add('e');
    }
    if (ferror(file)) {
        add('r');
    }
    add_text(" t=");
    add_number((DWORD)ftell(file));
}

/* `bytes` を mode で開き、buffering が 0 以上なら setvbuf して、WEOF まで読む。 */
static DWORD reads(const char *bytes, int length, const char *mode, int buffering) {
    FILE *file;
    int i;
    make(bytes, length);
    file = fopen(NAME, mode);
    if (buffering >= 0) {
        setvbuf(file, NULL, 4, 0);
    }
    for (i = 0; i < 12; i++) {
        WCHAR unit = i & 1 ? getwc(file) : fgetwc(file);
        add(' ');
        add_number(unit);
        if (unit == 0xFFFF) {
            break;
        }
    }
    add(' ');
    state(file);
    fclose(file);
    return 0;
}

static void dump(void) {
    unsigned char bytes[64];
    FILE *file = fopen(NAME, "rb");
    size_t length = fread(bytes, 1, sizeof bytes, file);
    size_t i;
    fclose(file);
    add(':');
    for (i = 0; i < length; i++) {
        add_hex(bytes[i], 2);
    }
}

static DWORD writes(const WCHAR *units, int count, const char *mode, int buffering) {
    FILE *file;
    int i;
    file = fopen(NAME, mode);
    if (buffering >= 0) {
        setvbuf(file, NULL, 4, 0);
    }
    for (i = 0; i < count; i++) {
        WCHAR got = i & 1 ? putwc(units[i], file) : fputwc(units[i], file);
        add(' ');
        add_number(got);
    }
    add(' ');
    state(file);
    fclose(file);
    dump();
    return 0;
}

static const WCHAR PLAIN[] = {'a', '\n', 0x7F, 0x80, 0xFF, '\r', 0x1A, 0};
static const WCHAR HIGH[] = {'a', 0x100, 'b', 0xFFFF, 0x3042, 0xD800};

/* 半端な読みと混ぜる。 */
static DWORD mixed(const char *mode) {
    FILE *file;
    make("abcdefgh", 8);
    file = fopen(NAME, mode);
    add(' ');
    add_number(fgetc(file));
    add(' ');
    add_number(fgetwc(file));
    add(' ');
    add_number(fgetc(file));
    add(' ');
    add_number(ungetc('X', file));
    add(' ');
    add_number(fgetwc(file));
    add(' ');
    add_number(fgetwc(file));
    add(' ');
    add_number(fgetwc(file));
    state(file);
    fclose(file);
    return 0;
}

static DWORD wrong_way(const char *mode, int read) {
    FILE *file;
    make("abcd", 4);
    file = fopen(NAME, mode);
    add(' ');
    add_number(read ? fgetwc(file) : fputwc('z', file));
    add(' ');
    state(file);
    fclose(file);
    dump();
    return 0;
}

static DWORD after_eof(const char *mode) {
    FILE *file;
    FILE *more;
    make("a", 1);
    file = fopen(NAME, mode);
    add(' ');
    add_number(fgetwc(file));
    add(' ');
    add_number(fgetwc(file));
    more = fopen(NAME, "ab");
    fputc('b', more);
    fputc('c', more);
    fclose(more);
    add(' ');
    add_number(fgetwc(file));
    state(file);
    fclose(file);
    return 0;
}

#define BYTES "a\r\nb\x80\xff\x00" "c\rd\x1a" "ef"
#define LENGTH 13

ROW(r_text, reads(BYTES, LENGTH, "r", -1))
ROW(r_binary, reads(BYTES, LENGTH, "rb", -1))
ROW(r_text_bare, reads(BYTES, LENGTH, "r", 1))
ROW(r_binary_bare, reads(BYTES, LENGTH, "rb", 1))
ROW(r_binary_odd, reads("abc", 3, "rb", -1))
ROW(r_binary_one, reads("a", 1, "rb", -1))
ROW(r_binary_odd_bare, reads("abc", 3, "rb", 1))
ROW(r_binary_plus, reads("abcd", 4, "r+b", -1))
ROW(r_empty, reads("", 0, "r", -1))
ROW(r_text_crlf, reads("\r\n\r\r\n\r", 6, "r", -1))
ROW(r_mixed_text, mixed("r"))
ROW(r_mixed_binary, mixed("rb"))
ROW(r_eof_text, after_eof("r"))
ROW(r_eof_binary, after_eof("rb"))
ROW(w_text, writes(PLAIN, 8, "w", -1))
ROW(w_binary, writes(PLAIN, 8, "wb", -1))
ROW(w_text_bare, writes(PLAIN, 8, "w", 1))
ROW(w_binary_bare, writes(PLAIN, 8, "wb", 1))
ROW(w_high_text, writes(HIGH, 6, "w", -1))
ROW(w_high_binary, writes(HIGH, 6, "wb", -1))
ROW(w_high_text_bare, writes(HIGH, 6, "w", 1))
ROW(w_read_only, wrong_way("r", 0))
ROW(w_read_only_binary, wrong_way("rb", 0))
ROW(r_write_only, wrong_way("a", 1))
ROW(r_write_only_binary, wrong_way("ab", 1))
ROW(n_fgetwc, fgetwc(NULL))
ROW(n_fputwc, fputwc('a', NULL))

static const Case CASES[] = {
    NAMED(r_text), NAMED(r_binary), NAMED(r_text_bare), NAMED(r_binary_bare), NAMED(r_binary_odd), NAMED(r_binary_one),
    NAMED(r_binary_odd_bare), NAMED(r_binary_plus), NAMED(r_empty), NAMED(r_text_crlf), NAMED(r_mixed_text),
    NAMED(r_mixed_binary), NAMED(r_eof_text), NAMED(r_eof_binary), NAMED(w_text), NAMED(w_binary), NAMED(w_text_bare),
    NAMED(w_binary_bare), NAMED(w_high_text), NAMED(w_high_binary), NAMED(w_high_text_bare), NAMED(w_read_only),
    NAMED(w_read_only_binary), NAMED(r_write_only), NAMED(r_write_only_binary), NAMED(n_fgetwc), NAMED(n_fputwc),
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtgetwc: start\r\n");
    run_cases(CASES, sizeof CASES / sizeof CASES[0]);
    put("crtgetwc: end\r\n");
    ExitProcess(42);
}
