/*
 * W の起動の部品 (MinGW の -municode) が呼ぶ関数と、文字を一つずつか一行ずつ書く関数の縦断シナリオ (msvcrt.dll):
 * _wcmdln、__wgetmainargs と __winitenv、__lconv_init、puts・putchar・putc、rewind、_getpid。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

static DWORD wide_hash(const unsigned short *text, DWORD hash) {
    for (; *text != 0; text++) {
        hash = hash * 31u + *text;
    }
    return hash * 31u + '|';
}

/* text をコマンド行として分け、引数の数と、全ての引数の混ぜた値を書く。 */
static void split_wide(const char *count_name, const char *hash_name, const unsigned short *text) {
    int argc = -1;
    unsigned short **argv = NULL;
    unsigned short **env = NULL;
    _startupinfo info = {0};
    unsigned short *saved = _wcmdln;
    DWORD hash = 0;
    int i;
    _wcmdln = (unsigned short *)text;
    if (__wgetmainargs(&argc, &argv, &env, 0, &info) != 0) {
        put("wgetmainargs failed\r\n");
    }
    _wcmdln = saved;
    for (i = 0; i < argc; i++) {
        hash = wide_hash(argv[i], hash);
    }
    line(count_name, (DWORD)argc);
    line(hash_name, hash);
    line("split.terminated", (DWORD)(argv[argc] == NULL));
}

static void chars_of(const char *name, const struct lconv *c) {
    put(name);
    line(".int_frac", (DWORD)(unsigned char)c->int_frac_digits);
    put(name);
    line(".frac", (DWORD)(unsigned char)c->frac_digits);
    put(name);
    line(".p_cs", (DWORD)(unsigned char)c->p_cs_precedes);
    put(name);
    line(".n_sign", (DWORD)(unsigned char)c->n_sign_posn);
}

static void startup(void) {
    int argc = -1;
    unsigned short **argv = NULL;
    unsigned short **env = NULL;
    _startupinfo info = {0};
    line("wcmdln.command_line", (DWORD)(_wcmdln == GetCommandLineW()));
    line("wcmdln.pointer", (DWORD)(__p__wcmdln() == &_wcmdln));
    line("winitenv.before", (DWORD)(__winitenv == NULL));
    line("winitenv.pointer", (DWORD)(__p___winitenv() == &__winitenv));
    line("wgetmainargs.result", (DWORD)__wgetmainargs(&argc, &argv, &env, 0, &info));
    line("wgetmainargs.argc", (DWORD)argc);
    line("wgetmainargs.argv_end", (DWORD)(argv != NULL && argv[argc] == NULL));
    line("wgetmainargs.argc_global", (DWORD)(__argc == argc));
    line("wgetmainargs.env", (DWORD)(env != NULL && (env[0] == NULL) == (_environ[0] == NULL)));
    line("winitenv.after", (DWORD)(__winitenv == NULL ? 0 : __winitenv == env ? 1 : 2));
    split_wide("split.quotes.argc", "split.quotes.args", (const unsigned short *)L"\"C:\\a b\\x.exe\" a\"b c\"d \"a\\\"b\"");
    split_wide("split.slashes.argc", "split.slashes.args", (const unsigned short *)L"x.exe a\\\\\\\\\"b c\"\t\u3042 \"\" ");
    split_wide("split.doubled.argc", "split.doubled.args", (const unsigned short *)L"x.exe \"a\"\"b\" c");
}

static void writing(void) {
    FILE *file;
    line("puts.result", (DWORD)(puts("puts line") >= 0));
    line("puts.empty", (DWORD)(puts("") >= 0));
    line("putchar.result", (DWORD)putchar('x'));
    line("putchar.wide", (DWORD)putchar(0x141));
    line("putc.result", (DWORD)putc('y', stdout));
    putchar('\n');
    fflush(stdout);

    file = fopen("crtwide.tmp", "w+");
    fputs("abc", file);
    rewind(file);
    line("rewind.first", (DWORD)fgetc(file));
    while (fgetc(file) != EOF) {
    }
    line("rewind.at_end", (DWORD)(feof(file) != 0));
    rewind(file);
    line("rewind.cleared", (DWORD)(feof(file) != 0));
    line("rewind.position", (DWORD)ftell(file));
    fclose(file);
    DeleteFileA("crtwide.tmp");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    chars_of("lconv.before", localeconv());
    __lconv_init();
    chars_of("lconv.after", localeconv());
    startup();
    line("getpid", (DWORD)(_getpid() == (int)GetCurrentProcessId()));
    writing();
    exit(42);
}
