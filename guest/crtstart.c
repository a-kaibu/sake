/*
 * C のランタイムの起動と終わりの縦断シナリオ (msvcrt.dll): コマンド行の指し先 (_acmdln)、
 * __getmainargs のコマンド行の分け方 (_acmdln を差し替えて、引用・\・空白・タブの組み合わせを
 * 分ける)、環境の写しと getenv、_initterm、atexit と _onexit、exit が登録した関数を逆の順に呼んで
 * 終わること。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

static DWORD text_hash(const char *text, DWORD hash) {
    for (; *text != 0; text++) {
        hash = hash * 31u + (unsigned char)*text;
    }
    return hash * 31u + '|';
}

/* text をコマンド行として分け、引数の数と、全ての引数の混ぜた値を書く。 */
static void split_lines(const char *count_name, const char *hash_name, const char *text) {
    int argc = -1;
    char **argv = NULL;
    char **env = NULL;
    _startupinfo info = {0};
    char *saved = _acmdln;
    DWORD hash = 0;
    int i;
    _acmdln = (char *)text;
    if (__getmainargs(&argc, &argv, &env, 0, &info) != 0) {
        put("getmainargs failed\r\n");
    }
    _acmdln = saved;
    for (i = 0; i < argc; i++) {
        hash = text_hash(argv[i], hash);
    }
    line(count_name, (DWORD)argc);
    line(hash_name, hash);
    if (argv[argc] != NULL) {
        put("argv not terminated\r\n");
    }
}

/* 空のコマンド行は実行ファイルのパスを分ける。パス (置いた所で変わる) は書かず、argv[0] がパスの
 * 先頭の、空白か終わりまでの部分であることだけを書く。 */
static void empty_line(void) {
    static char path[261];
    int argc = -1;
    char **argv = NULL;
    char **env = NULL;
    _startupinfo info = {0};
    char *saved = _acmdln;
    DWORD i;
    int same = 1;
    GetModuleFileNameA(NULL, path, sizeof(path));
    _acmdln = (char *)"";
    if (__getmainargs(&argc, &argv, &env, 0, &info) != 0) {
        put("getmainargs failed\r\n");
    }
    _acmdln = saved;
    line("split.empty.argc", (DWORD)argc);
    for (i = 0; argv[0][i] != 0; i++) {
        if (argv[0][i] != path[i]) {
            same = 0;
        }
    }
    line("split.empty.is_path", (DWORD)(same && i > 0 && (path[i] == 0 || path[i] == ' ')));
}

static void splitting(void) {
    split_lines("split.quoted_exe.argc", "split.quoted_exe.args", "\"C:\\a b\\x.exe\" one two");
    split_lines("split.inner_quotes.argc", "split.inner_quotes.args", "x.exe a\"b c\"d");
    split_lines("split.escaped_quote.argc", "split.escaped_quote.args", "x.exe \"a\\\"b\"");
    split_lines("split.even_slashes.argc", "split.even_slashes.args", "x.exe a\\\\\\\\\"b c\"");
    split_lines("split.odd_slashes.argc", "split.odd_slashes.args", "x.exe a\\\\\\\"b");
    split_lines("split.doubled_quote.argc", "split.doubled_quote.args", "x.exe \"a\"\"b\" c");
    split_lines("split.trailing_space.argc", "split.trailing_space.args", "x.exe   ");
    split_lines("split.tab.argc", "split.tab.args", "x.exe\targ\t\tnext");
    split_lines("split.open_exe.argc", "split.open_exe.args", "\"x.exe");
    split_lines("split.plain_slashes.argc", "split.plain_slashes.args", "x.exe a\\b\\c d\\");
    split_lines("split.empty_arg.argc", "split.empty_arg.args", "x.exe \"\" \"\"");
    split_lines("split.after_exe.argc", "split.after_exe.args", "\"C:\\x\"y z");
    split_lines("split.exe_slashes.argc", "split.exe_slashes.args", "\"C:\\dir\\\\\" rest");
    split_lines("split.open_quote.argc", "split.open_quote.args", "x.exe \"a b");
    empty_line();
}

static DWORD calls;

static void __cdecl first_init(void) {
    calls = calls * 10u + 1u;
}

static void __cdecl second_init(void) {
    calls = calls * 10u + 2u;
}

static void __cdecl exit_first(void) {
    put("exit.first\r\n");
}

static void __cdecl exit_second(void) {
    put("exit.second\r\n");
}

static int __cdecl exit_onexit(void) {
    put("exit.onexit\r\n");
    return 0;
}

void entry(void) {
    _PVFV table[4];
    int argc = 0;
    char **argv = NULL;
    char **env = NULL;
    _startupinfo info = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtstart: start\r\n");

    line("acmdln.command_line", (DWORD)(_acmdln == GetCommandLineA()));
    line("acmdln.pointer", (DWORD)(__p__acmdln() == &_acmdln));
    line("initenv.before", (DWORD)(__initenv == NULL ? 0 : __initenv == _environ ? 1 : 2));
    line("fmode.initial", (DWORD)*__p__fmode());
    line("fmode.pointer", (DWORD)(__p__fmode() == &_fmode));
    line("commode.pointer", (DWORD)(__p__commode() == &_commode));
    line("commode.initial", (DWORD)*__p__commode());
    line("mb_cur_max", (DWORD)__mb_cur_max);
    __set_app_type(1);
    __setusermatherr(NULL);

    line("getmainargs.result", (DWORD)__getmainargs(&argc, &argv, &env, 0, &info));
    line("getmainargs.argc", (DWORD)argc);
    line("getmainargs.env", (DWORD)(env == _environ));
    line("getmainargs.argv_end", (DWORD)(argv != NULL && argv[argc] == NULL));
    line("getmainargs.globals", (DWORD)(__argc == argc && __argv == argv));
    line("initenv.after", (DWORD)(__initenv == NULL ? 0 : __initenv == _environ ? 1 : 2));
    splitting();

    SetEnvironmentVariableA("SAKE_LATER", "x");
    line("getenv.later", (DWORD)(getenv("SAKE_LATER") == NULL));
    line("getenv.missing", (DWORD)(getenv("SAKE_NEVER_SET") == NULL));

    table[0] = first_init;
    table[1] = NULL;
    table[2] = second_init;
    table[3] = first_init;
    _initterm(table, table + 3);
    line("initterm.calls", calls);

    line("atexit.first", (DWORD)atexit(exit_first));
    line("onexit.same", (DWORD)(_onexit(exit_onexit) == exit_onexit));
    line("atexit.second", (DWORD)atexit(exit_second));
    put("crtstart: exit\r\n");
    exit(42);
}
