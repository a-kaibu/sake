/*
 * "C" のロケールとエラーの文の縦断シナリオ (msvcrt.dll の setlocale・localeconv・strerror・wcslen):
 *
 * - setlocale は "C" と NULL (問い合わせ) を全ての分類で受け、範囲の外の分類は NULL を返す。
 * - localeconv は "C" の数の書き方 (小数点 "."、他は空の列と CHAR_MAX) を返す。
 * - strerror は 0 から 43 までと範囲の外の番号の文を、スレッドごとの一つの緩衝に書いて返す。
 * - wcslen は広い文字の列の長さを返す。
 *
 * 全て stdout に書き、最後に fflush する。
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

static const char *shown(const char *text) {
    return text == NULL ? "(NULL)" : text;
}

static void locales(void) {
    int category;
    for (category = -1; category <= 6; category++) {
        *_errno() = 0;
        fprintf(stdout, "setlocale.query.%d=[%s] errno=%d\n", category, shown(setlocale(category, NULL)), *_errno());
    }
    for (category = 0; category <= 5; category++) {
        fprintf(stdout, "setlocale.c.%d=[%s]\n", category, shown(setlocale(category, "C")));
    }
    fprintf(stdout, "setlocale.after=[%s]\n", shown(setlocale(LC_ALL, NULL)));
}

static void conventions(void) {
    struct lconv *c = localeconv();
    fprintf(stdout, "lconv.same=%d\n", (int)(c == localeconv()));
    fprintf(stdout, "lconv.text=[%s][%s][%s][%s][%s][%s][%s][%s][%s][%s]\n", c->decimal_point, c->thousands_sep,
            c->grouping, c->int_curr_symbol, c->currency_symbol, c->mon_decimal_point, c->mon_thousands_sep,
            c->mon_grouping, c->positive_sign, c->negative_sign);
    fprintf(stdout, "lconv.numbers=[%d][%d][%d][%d][%d][%d][%d][%d]\n", c->int_frac_digits, c->frac_digits,
            c->p_cs_precedes, c->p_sep_by_space, c->n_cs_precedes, c->n_sep_by_space, c->p_sign_posn, c->n_sign_posn);
}

static char *other_message;

static DWORD WINAPI other_thread(LPVOID parameter) {
    (void)parameter;
    other_message = strerror(2);
    return 0;
}

static void messages(void) {
    int number;
    char *first;
    HANDLE thread;
    for (number = -2; number <= 45; number++) {
        fprintf(stdout, "strerror.%d=[%s]\n", number, strerror(number));
    }
    fprintf(stdout, "strerror.big=[%s]\n", strerror(1000));
    first = strerror(1);
    fprintf(stdout, "strerror.same_buffer=%d\n", (int)(first == strerror(2)));
    fprintf(stdout, "strerror.overwritten=[%s]\n", first);
    thread = CreateThread(NULL, 0, other_thread, NULL, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    fprintf(stdout, "strerror.thread_buffer=%d\n", (int)(other_message != first));
}

static void wide(void) {
    static const unsigned short empty[] = {0};
    static const unsigned short text[] = {'s', 'a', 'k', 'e', 0x3042, 0};
    fprintf(stdout, "wcslen=[%u][%u]\n", (unsigned int)wcslen(empty), (unsigned int)wcslen(text));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    fprintf(stdout, "locale: start\n");
    locales();
    conventions();
    messages();
    wide();
    fprintf(stdout, "locale: done\n");
    fflush(stdout);
    ExitProcess(42);
}
