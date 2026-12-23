#include "internal.h"

/* ---- fopen の開き方の字 ----------------------------------------------------------------------- */

#define MODE_BAD 0
#define MODE_OK 1
#define MODE_CODED 2

/* 空白の先へ進む。 */
static const char *past_spaces(const char *text) {
    while (*text == ' ') {
        text++;
    }
    return text;
}

/* 開き方の終わりの `, ccs = 名前` (文字の符号化) を読めるか。名前だけが大文字と小文字を区別しない。 */
static int names_coding(const char *text) {
    static const char *const NAMES[3] = {"UTF-8", "UTF-16LE", "UNICODE"};
    int i;
    text = past_spaces(text);
    if (strncmp(text, "ccs", 3) != 0) {
        return 0;
    }
    text = past_spaces(text + 3);
    if (*text != '=') {
        return 0;
    }
    text = past_spaces(text + 1);
    for (i = 0; i < 3; i++) {
        size_t length = strlen(NAMES[i]);
        if (_strnicmp(text, NAMES[i], length) == 0 && *past_spaces(text + length) == 0) {
            return 1;
        }
    }
    return 0;
}

/* 開き方の一字を読んだ答え。 */
typedef enum {
    /* 読んだ。 */
    LETTER_TAKEN,
    /* 同じ組の字が前にあった。そこで読み終える。 */
    LETTER_AGAIN,
    /* 開き方の字でない。 */
    LETTER_BAD,
} Letter;

/* 印 bits を、組 group の印がまだ無ければ足す。 */
static Letter add_once(int *flags, int group, int bits) {
    if ((*flags & group) != 0) {
        return LETTER_AGAIN;
    }
    *flags |= bits;
    return LETTER_TAKEN;
}

static Letter mode_letter(char letter, int *open_flags, int *flag, int *commit_set) {
    switch (letter) {
    case '+':
        if ((*open_flags & O_RDWR) != 0) {
            return LETTER_AGAIN;
        }
        *open_flags = (*open_flags | O_RDWR) & ~(O_RDONLY | O_WRONLY);
        *flag = (*flag | IORW) & ~(IOREAD | IOWRT);
        return LETTER_TAKEN;
    case 'b':
        return add_once(open_flags, O_TEXT | O_BINARY, O_BINARY);
    case 't':
        return add_once(open_flags, O_TEXT | O_BINARY, O_TEXT);
    case 'c':
    case 'n':
        if (*commit_set) {
            return LETTER_AGAIN;
        }
        *commit_set = 1;
        *flag = letter == 'c' ? *flag | IOCOMMIT : *flag & ~IOCOMMIT;
        return LETTER_TAKEN;
    case 'S':
        return add_once(open_flags, O_SEQUENTIAL | O_RANDOM, O_SEQUENTIAL);
    case 'R':
        return add_once(open_flags, O_SEQUENTIAL | O_RANDOM, O_RANDOM);
    case 'T':
        return add_once(open_flags, O_SHORT_LIVED, O_SHORT_LIVED);
    case 'D':
        return add_once(open_flags, O_TEMPORARY, O_TEMPORARY);
    case ' ':
    case 'N':
    case 'a':
    case 'w':
        /* N (ハンドルを子へ渡さない) は sake の番号に差が無い。後ろの a と w は Windows の msvcrt が読み飛ばす。 */
        return LETTER_TAKEN;
    default:
        return LETTER_BAD;
    }
}

/* 開き方の文字を読み、低水準の開き方と流れの印にする (msvcrt の _openfile)。読めれば MODE_OK、文字の符号化の指定があれば
 * MODE_CODED、読めなければ MODE_BAD (引数の誤り)。同じ組の字が二つあれば、その後には空白しか置けない。 */
static int parse_mode(const char *mode, int *flags, int *stream_flags) {
    int parsed = MODE_OK;
    int commit_set = 0;
    *stream_flags = _commode;
    mode = past_spaces(mode);
    switch (*mode) {
    case 'r':
        *flags = O_RDONLY;
        *stream_flags |= IOREAD;
        break;
    case 'w':
        *flags = O_WRONLY | O_CREAT | O_TRUNC;
        *stream_flags |= IOWRT;
        break;
    case 'a':
        *flags = O_WRONLY | O_CREAT | O_APPEND;
        *stream_flags |= IOWRT;
        break;
    default:
        parsed = MODE_BAD;
        break;
    }
    while (parsed == MODE_OK && *++mode != 0) {
        Letter letter;
        if (*mode == ',') {
            parsed = names_coding(mode + 1) ? MODE_CODED : MODE_BAD;
            break;
        }
        letter = mode_letter(*mode, flags, stream_flags, &commit_set);
        if (letter == LETTER_AGAIN) {
            parsed = *past_spaces(mode + 1) == 0 ? MODE_OK : MODE_BAD;
            break;
        }
        parsed = letter == LETTER_BAD ? MODE_BAD : MODE_OK;
    }
    if (parsed == MODE_BAD) {
        invalid_parameter();
    }
    return parsed;
}
