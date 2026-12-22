/*
 * 長さを確かめる文字列の関数 (`strcpy_s` の仲間) のゲストの型紙。UNIT と関数の名前を決めた crtsafe.c・wcssafe.c が取り込む。
 *
 * 入れ物は 8 単位で、呼ぶ前に終わりの後を `~` で埋める。行は `札=答え印:入れ物` の並び (印と入れ物の形は safecall.h)。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

#define ROOM 8
#include "safecall.h"

IMPORT int COPY(UNIT *to, size_t size, const UNIT *from);
IMPORT int CAT(UNIT *to, size_t size, const UNIT *from);
IMPORT int COPY_N(UNIT *to, size_t size, const UNIT *from, size_t count);
IMPORT int CAT_N(UNIT *to, size_t size, const UNIT *from, size_t count);
IMPORT UNIT *TOKEN(UNIT *text, const UNIT *set, UNIT **next);

static UNIT source[ROOM + 1];
static UNIT *next;

/* `text` を `length` 個の `first` からの続きの字と 0 にし、残りを `~` で埋める。 */
static void spell(UNIT *text, DWORD length, char first) {
    DWORD at;
    for (at = 0; at < ROOM; at++) {
        text[at] = (UNIT)(at < length ? first + (char)at : at == length ? 0 : '~');
    }
}

/* 写す数。末は「入るだけ」(_TRUNCATE)。 */
static const DWORD COUNTS[7] = {0, 1, 2, 3, 4, 5, 0xFFFFFFFFu};

/* `copy.<大きさ>.<元の長さ>`。 */
static void copies(void) {
    DWORD size, length;
    for (size = 0; size < 7; size++) {
        for (length = 0; length < 7; length++) {
            int answer;
            spell(buffer, 3, 'A');
            spell(source, length, 'a');
            begin();
            answer = COPY(buffer, size, source);
            add_label("copy", size, length);
            add_answer(answer);
            finish();
        }
    }
}

/* `cat.<大きさ>.<先の長さ>` に、元の長さ 0 から 4 の答えを並べる。 */
static void cats(void) {
    DWORD size, have, length;
    for (size = 0; size < 7; size++) {
        for (have = 0; have < 7; have++) {
            add_label("cat", size, have);
            for (length = 0; length < 5; length++) {
                int answer;
                spell(buffer, have, 'A');
                spell(source, length, 'a');
                begin();
                answer = CAT(buffer, size, source);
                add_answer(answer);
            }
            finish();
        }
    }
}

/* `ncopy.<大きさ>.<元の長さ>` に、写す数ごとの答えを並べる。 */
static void counted_copies(void) {
    DWORD size, length, at;
    for (size = 0; size < 6; size++) {
        for (length = 0; length < 6; length++) {
            add_label("ncopy", size, length);
            for (at = 0; at < 7; at++) {
                int answer;
                spell(buffer, 3, 'A');
                spell(source, length, 'a');
                begin();
                answer = COPY_N(buffer, size, source, COUNTS[at]);
                add_answer(answer);
            }
            finish();
        }
    }
}

/* `ncat.<大きさ>.<先の長さ>.<元の長さ>` に、写す数ごとの答えを並べる。 */
static void counted_cats(void) {
    DWORD size, have, length, at;
    for (size = 0; size < 6; size++) {
        for (have = 0; have < 6; have++) {
            for (length = 0; length < 5; length++) {
                add_text("ncat.");
                add_number(size);
                add('.');
                add_number(have);
                add('.');
                add_number(length);
                add('=');
                for (at = 0; at < 7; at++) {
                    int answer;
                    spell(buffer, have, 'A');
                    spell(source, length, 'a');
                    begin();
                    answer = CAT_N(buffer, size, source, COUNTS[at]);
                    add_answer(answer);
                }
                finish();
            }
        }
    }
}

/* `token.<字の並び>`: `a`・`,`・空白の長さ 0 から 5 の全ての並びを `,` と空白で分ける。札は `位置+長さ`、末は `next` の位置。 */
static void tokens(void) {
    static const char LETTERS[3] = {'a', ',', ' '};
    static const UNIT SET[3] = {',', ' ', 0};
    DWORD length, code, at, end;
    for (length = 0, end = 1; length < 6; length++, end *= 3) {
        for (code = 0; code < end; code++) {
            DWORD rest = code;
            UNIT *token;
            add_text("token.");
            for (at = 0; at < length; at++) {
                char letter = LETTERS[rest % 3];
                rest /= 3;
                buffer[at] = (UNIT)letter;
                add(letter == ' ' ? '_' : letter);
            }
            buffer[length] = 0;
            next = NULL;
            begin();
            token = TOKEN(buffer, SET, &next);
            add('=');
            while (token != NULL) {
                add_number((DWORD)(token - buffer));
                add('>');
                add_number((DWORD)(next - buffer));
                add(' ');
                token = TOKEN(NULL, SET, &next);
            }
            add('|');
            add_number(next == NULL ? 0xFFu : (DWORD)(next - buffer));
            add(':');
            add_units(buffer, length + 1);
            add_marks();
            finish();
        }
    }
}

/* 先を `ABC` にした入れ物。 */
static UNIT *filled_buffer(void) {
    spell(buffer, 3, 'A');
    spell(source, 2, 'a');
    return buffer;
}

ROW(copy_to, COPY(NULL, 4, source))
ROW(copy_to_zero, COPY(NULL, 0, source))
ROW(copy_from, answered(COPY(filled_buffer(), 4, NULL)))
ROW(copy_from_zero, answered(COPY(filled_buffer(), 0, NULL)))
ROW(copy_huge, answered(COPY(filled_buffer(), 0xFFFFFFFFu, source)))
ROW(copy_most, answered(COPY(filled_buffer(), 0x7FFFFFFFu, source)))
ROW(cat_to, CAT(NULL, 4, source))
ROW(cat_from, answered(CAT(filled_buffer(), 8, NULL)))
ROW(cat_from_full, answered(CAT(filled_buffer(), 2, NULL)))
ROW(cat_huge, answered(CAT(filled_buffer(), 0xFFFFFFFFu, source)))
ROW(ncopy_to, COPY_N(NULL, 4, source, 1))
ROW(ncopy_to_none, COPY_N(NULL, 0, source, 0))
ROW(ncopy_to_size, COPY_N(NULL, 4, source, 0))
ROW(ncopy_to_count, COPY_N(NULL, 0, source, 1))
ROW(ncopy_all_none, COPY_N(NULL, 0, NULL, 0))
ROW(ncopy_from, answered(COPY_N(filled_buffer(), 8, NULL, 1)))
ROW(ncopy_from_none, answered(COPY_N(filled_buffer(), 8, NULL, 0)))
ROW(ncopy_huge, answered(COPY_N(filled_buffer(), 0xFFFFFFFFu, source, 1)))
ROW(ncopy_minus, answered(COPY_N(filled_buffer(), 8, source, 0x80000000u)))
ROW(ncat_to, CAT_N(NULL, 4, source, 1))
ROW(ncat_to_none, CAT_N(NULL, 0, source, 0))
ROW(ncat_all_none, CAT_N(NULL, 0, NULL, 0))
ROW(ncat_from, answered(CAT_N(filled_buffer(), 8, NULL, 1)))
ROW(ncat_from_none, answered(CAT_N(filled_buffer(), 8, NULL, 0)))
ROW(ncat_from_full, answered(CAT_N(filled_buffer(), 2, NULL, 0)))
ROW(ncat_huge, answered(CAT_N(filled_buffer(), 0xFFFFFFFFu, source, 1)))
ROW(token_next, given(TOKEN(filled_buffer(), source, NULL)))
ROW(token_set, given(TOKEN(filled_buffer(), NULL, &next)))
ROW(token_first, (next = NULL, given(TOKEN(NULL, source, &next))))
ROW(token_empty_set, given(TOKEN(filled_buffer(), source + 2, &next)))

static const Case CASES[] = {
    NAMED(copy_to), NAMED(copy_to_zero), NAMED(copy_from), NAMED(copy_from_zero), NAMED(copy_huge), NAMED(copy_most),
    NAMED(cat_to), NAMED(cat_from), NAMED(cat_from_full), NAMED(cat_huge), NAMED(ncopy_to), NAMED(ncopy_to_none),
    NAMED(ncopy_to_size), NAMED(ncopy_to_count), NAMED(ncopy_all_none), NAMED(ncopy_from), NAMED(ncopy_from_none),
    NAMED(ncopy_huge), NAMED(ncopy_minus), NAMED(ncat_to), NAMED(ncat_to_none), NAMED(ncat_all_none), NAMED(ncat_from),
    NAMED(ncat_from_none), NAMED(ncat_from_full), NAMED(ncat_huge), NAMED(token_next), NAMED(token_set), NAMED(token_first),
    NAMED(token_empty_set),
};

void entry(void) {
    void *watch;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    watch = AddVectoredExceptionHandler(1, noticed);
    copies();
    cats();
    counted_copies();
    counted_cats();
    tokens();
    RemoveVectoredExceptionHandler(watch);
    run_cases(CASES, sizeof(CASES) / sizeof(CASES[0]));
    put(NAME ": end\r\n");
    ExitProcess(42);
}
