/*
 * msvcrt.dll の fopen の開き方の字と、開いた流れの性質。ファイル crtopened.tmp は、行ごとに "ab\r\ncd" に戻す。
 *
 * 行は `開き方=開いた流れの印 (_flag):fgetc の答え:fputc の答え e<fputc の errno>:fclose の答え:閉じた後のファイルの中身`。開けなければ `errno`。
 * 中身は CR を `r`、LF を `n` 、^Z を `z` と書く。`twice.<字>` は、同じ字を二つ続けた後の字 (`+`、字が `+` なら `b`) を読むか (`.`) 誤りとするか (`?`)。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define UNIT char
#define ROOM 8
#include "safecall.h"

#define NAME "crtopened.tmp"

IMPORT int remove(const char *path);

/* 流れの _flag の、開き方で決まる印 (_IOREAD・_IOWRT・_IORW・_IOCOMMIT)。 */
#define OPENED_FLAGS 0x4083

static void restore(void) {
    FILE *stream = fopen(NAME, "wb");
    fputs("ab\r\ncd", stream);
    fclose(stream);
}

static void add_file(void) {
    FILE *stream = fopen(NAME, "rb");
    int c;
    if (stream == NULL) {
        add('-');
        return;
    }
    while ((c = fgetc(stream)) != EOF) {
        add(c == '\r' ? 'r' : c == '\n' ? 'n' : c == 26 ? 'z' : (char)c);
    }
    fclose(stream);
}

static void opened(const char *mode) {
    FILE *stream;
    restore();
    add_text(mode);
    add('=');
    begin();
    stream = fopen(NAME, mode);
    if (stream == NULL) {
        add_number((DWORD)*_errno());
        finish();
        return;
    }
    add_number((DWORD)stream->_flag & OPENED_FLAGS);
    add(':');
    add_number((DWORD)fgetc(stream));
    add(':');
    fseek(stream, 0, 0);
    begin();
    add_number((DWORD)fputc('\n', stream));
    add('e');
    add_number((DWORD)*_errno());
    add(':');
    add_number((DWORD)fclose(stream));
    add(':');
    add_file();
    finish();
}

/* 書き出しを OS に確かめる流れ (`c`) の fflush の答え。`flush.開き方=答え印`。 */
static void flushed(const char *mode) {
    FILE *stream;
    restore();
    add_text("flush.");
    add_text(mode);
    add('=');
    stream = fopen(NAME, mode);
    begin();
    add_number((DWORD)fflush(stream));
    add_marks();
    if (fputc('x', stream) != EOF) {
        add(' ');
        begin();
        add_number((DWORD)fflush(stream));
        add_marks();
        add(':');
        add_file();
    }
    fclose(stream);
    finish();
}

/* ^Z で終わるファイルを開いて閉じる。`tail.開き方=fgetc の答え:中身` (^Z は `z`)。 */
static void ended(const char *mode, const char *text, DWORD length) {
    FILE *stream = fopen(NAME, "wb");
    fwrite(text, 1, length, stream);
    fclose(stream);
    add_text("tail.");
    add_text(mode);
    add('.');
    add_number(length);
    add('=');
    begin();
    stream = fopen(NAME, mode);
    add_marks();
    add(' ');
    add_number((DWORD)fgetc(stream));
    add(',');
    add_number((DWORD)ftell(stream));
    fclose(stream);
    add(':');
    add_file();
    finish();
}

/* 緩衝のある流れから読み書きの印を消したときの ftell。`bare=答え印`。 */
static void bare(void) {
    FILE *stream = fopen(NAME, "rb");
    int kept = stream->_flag;
    fgetc(stream);
    stream->_flag &= ~0x0083;
    begin();
    add_text("bare=");
    add_number((DWORD)ftell(stream));
    add_marks();
    stream->_flag |= kept;
    fclose(stream);
    finish();
}

void entry(void) {
    static const char *const MODES[46] = {
        "r", "w", "a", "r+", "w+", "a+", "rb", "wb", "ab", "rb+", "r+b", "wb+", "ab+", "rt", "wt", "at", "rw", "ra", "ww", "wa", "aw", "aa", "rw+",
        "ra+", "r+w", "wa+", "aw+", "rc", "wc", "rn", "wn", "wcn", "wnc", "rN", "wN", "rS", "rR", "wS", "wR", "rST", "rT", "wT", "rbt", "rtb", "wbt", "r+ b",
    };
    static const char *const FLUSHES[7] = {"rc", "wc", "ac", "r+c", "w+c", "w", "r"};
    static const char *const ENDS[8] = {"r", "r+", "a", "a+", "rb+", "ab+", "rt+", "r+S"};
    static const char *const TWICE[14] = {
        "r++b", "rbb+", "rtt+", "rcc+", "rnn+", "rNN+", "rSS+", "rRR+", "rTT+", "rDD+", "rww+", "raa+", "rwa+", "r  +",
    };
    DWORD at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtopened: start\r\n");
    AddVectoredExceptionHandler(1, noticed);
    for (at = 0; at < 46; at++) {
        opened(MODES[at]);
    }
    for (at = 0; at < 7; at++) {
        flushed(FLUSHES[at]);
    }
    for (at = 0; at < 8; at++) {
        ended(ENDS[at], "ab\032", 3);
        ended(ENDS[at], "\032", 1);
        ended(ENDS[at], "a\032b\032\032", 5);
        ended(ENDS[at], "ab\032c", 4);
    }
    bare();
    remove(NAME);
    for (at = 0; at < 14; at++) {
        add_text("twice.");
        add_text(TWICE[at]);
        add('=');
        begin();
        fopen(NAME, TWICE[at]);
        add(*_errno() == 2 ? '.' : '?');
        finish();
    }
    put("crtopened: end\r\n");
    ExitProcess(42);
}
