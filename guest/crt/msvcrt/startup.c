#include "internal.h"

/* ---- 起動と終わり -------------------------------------------------------------------------- */

/* 実行ファイルの起動の部品 (MinGW の crt2 や MSVC の mainCRTStartup) が呼ぶ関数と変数。 */

char *_acmdln;
char **__initenv;
char **_environ;
int __argc;
char **__argv;
int _fmode;
int _commode;
/* 今のロケールの多バイト文字の最も長いバイト数 ("C" のロケールで 1)。 */
int __mb_cur_max = 1;
/* W の起動の部品 (MinGW の -municode) の変数。__winitenv は __wgetmainargs が作るワイドの環境。 */
WCHAR *_wcmdln;
WCHAR **__winitenv;
static WCHAR **wide_environ;
static WCHAR **wide_argv;
static int app_type;
static void *user_matherr;

/* atexit・_onexit で登録した関数 (登録の順)。exit と _cexit が逆の順に呼び、答えは見ない (atexit の関数は答えを持たない)。 */
typedef int(__cdecl *OnExit)(void);
static OnExit *exits;
static size_t exit_count;
static size_t exit_room;

static int same_name(const char *entry, const char *name, size_t n) {
    size_t i;
    for (i = 0; i < n; i++) {
        if (tolower((unsigned char)entry[i]) != tolower((unsigned char)name[i])) {
            return 0;
        }
    }
    return entry[n] == '=';
}

/* プロセスの初めの環境の写しから _environ を作る (= で始まる隠れた変数は入れない)。 */
static int build_environ(void) {
    char *block = GetEnvironmentStringsA();
    char *p;
    size_t count = 0;
    size_t i = 0;
    if (block == NULL) {
        return 0;
    }
    for (p = block; *p != 0; p += strlen(p) + 1) {
        if (*p != '=') {
            count++;
        }
    }
    _environ = (char **)allocate((count + 1) * sizeof(char *));
    if (_environ == NULL) {
        FreeEnvironmentStringsA(block);
        return 0;
    }
    for (p = block; *p != 0; p += strlen(p) + 1) {
        if (*p != '=') {
            size_t n = strlen(p) + 1;
            _environ[i] = (char *)allocate(n);
            if (_environ[i] == NULL) {
                FreeEnvironmentStringsA(block);
                return 0;
            }
            memcpy(_environ[i], p, n);
            i++;
        }
    }
    _environ[i] = NULL;
    FreeEnvironmentStringsA(block);
    return 1;
}

/* プロセスの環境の写しから wide_environ を作る (= で始まる隠れた変数は入れない)。 */
static int build_wide_environ(void) {
    WCHAR *block = GetEnvironmentStringsW();
    WCHAR *p;
    WCHAR **entries;
    size_t count = 0;
    size_t i = 0;
    if (block == NULL) {
        return 0;
    }
    for (p = block; *p != 0; p += wcslen(p) + 1) {
        if (*p != '=') {
            count++;
        }
    }
    entries = (WCHAR **)allocate((count + 1) * sizeof(WCHAR *));
    if (entries == NULL) {
        FreeEnvironmentStringsW(block);
        return 0;
    }
    for (p = block; *p != 0; p += wcslen(p) + 1) {
        if (*p != '=') {
            size_t n = (wcslen(p) + 1) * sizeof(WCHAR);
            entries[i] = (WCHAR *)allocate(n);
            if (entries[i] == NULL) {
                FreeEnvironmentStringsW(block);
                return 0;
            }
            memcpy(entries[i], p, n);
            i++;
        }
    }
    entries[i] = NULL;
    FreeEnvironmentStringsW(block);
    wide_environ = entries;
    return 1;
}

static int startup_start(void) {
    _acmdln = (char *)GetCommandLineA();
    _wcmdln = (WCHAR *)GetCommandLineW();
    if (!build_environ()) {
        return 0;
    }
    __initenv = _environ;
    return 1;
}

char **__p__acmdln(void) {
    return &_acmdln;
}

char ***__p___initenv(void) {
    return &__initenv;
}

WCHAR **__p__wcmdln(void) {
    return &_wcmdln;
}

WCHAR ***__p___winitenv(void) {
    return &__winitenv;
}

int *__p__fmode(void) {
    return &_fmode;
}

int *__p__commode(void) {
    return &_commode;
}

void __set_app_type(int type) {
    app_type = type;
}

void __setusermatherr(void *handler) {
    user_matherr = handler;
}

#include "bytes.h"
#include "split.h"
#include "unnamed.h"
#include "units.h"
#include "split.h"
#include "unnamed.h"

typedef struct {
    int new_mode;
} StartupInfo;

/* 実行ファイルのパス (MAX_PATH 文字と 0)。 */
static char program_path[261];

/* _acmdln を分けて __argc と __argv にし、引数の数・argv・環境を返す。成功は 0、領域が取れなければ
 * -1。Windows の msvcrt と同じく、コマンド行が空なら実行ファイルのパスを分ける。 */
int __getmainargs(int *argc, char ***argv, char ***env, int wildcard, StartupInfo *info) {
    int count;
    size_t chars;
    char **block;
    const char *text = _acmdln;
    (void)info;
    if (text == NULL || *text == 0) {
        GetModuleFileNameA(NULL, program_path, sizeof(program_path) - 1);
        text = program_path;
    }
    if (wildcard != 0 && (strchr(text, '*') != NULL || strchr(text, '?') != NULL)) {
        CrtUnsupported("__getmainargs", "ワイルドカードを含む引数の展開 (dowildcard)");
    }
    split_bytes(text, NULL, NULL, &count, &chars);
    block = (char **)allocate((size_t)(count + 1) * sizeof(char *) + chars);
    if (block == NULL) {
        return -1;
    }
    split_bytes(text, block, (char *)(block + count + 1), &count, &chars);
    __argc = count;
    __argv = block;
    *argc = __argc;
    *argv = __argv;
    *env = _environ;
    return 0;
}

/* 実行ファイルのパス (MAX_PATH 文字と 0)。 */
static WCHAR wide_program_path[261];

/* __getmainargs の W 版: _wcmdln を分け、引数の数・argv・ワイドの環境を返す。 */
int __wgetmainargs(int *argc, WCHAR ***argv, WCHAR ***env, int wildcard, StartupInfo *info) {
    int count;
    size_t chars;
    WCHAR **block;
    const WCHAR *text = _wcmdln;
    (void)info;
    if (text == NULL || *text == 0) {
        GetModuleFileNameW(NULL, wide_program_path, sizeof(wide_program_path) / sizeof(WCHAR) - 1);
        text = wide_program_path;
    }
    if (wildcard != 0 && (wcschr(text, '*') != NULL || wcschr(text, '?') != NULL)) {
        CrtUnsupported("__wgetmainargs", "ワイルドカードを含む引数の展開 (dowildcard)");
    }
    split_units(text, NULL, NULL, &count, &chars);
    block = (WCHAR **)allocate((size_t)(count + 1) * sizeof(WCHAR *) + chars * sizeof(WCHAR));
    if (block == NULL || (wide_environ == NULL && !build_wide_environ())) {
        return -1;
    }
    split_units(text, block, (WCHAR *)(block + count + 1), &count, &chars);
    __winitenv = wide_environ;
    __argc = count;
    wide_argv = block;
    *argc = __argc;
    *argv = wide_argv;
    *env = wide_environ;
    return 0;
}

int _getpid(void) {
    return (int)GetCurrentProcessId();
}

typedef void(__cdecl *Init)(void);

void _initterm(Init *begin, Init *end) {
    for (; begin < end; begin++) {
        if (*begin != NULL) {
            (**begin)();
        }
    }
}

/* 関数を登録する。領域が取れなければ NULL。 */
OnExit _onexit(OnExit function) {
    OnExit result = function;
    lock_number(EXIT_LOCK1);
    if (exit_count == exit_room) {
        size_t room = exit_room == 0 ? 32 : exit_room * 2;
        OnExit *grown = (OnExit *)allocate(room * sizeof(OnExit));
        if (grown == NULL) {
            result = NULL;
        } else {
            if (exits != NULL) {
                memcpy(grown, exits, exit_count * sizeof(OnExit));
                free(exits);
            }
            exits = grown;
            exit_room = room;
        }
    }
    if (result != NULL) {
        exits[exit_count++] = function;
    }
    unlock_number(EXIT_LOCK1);
    return result;
}

int atexit(OnExit function) {
    return _onexit(function) == NULL ? -1 : 0;
}

/* 呼ぶ側の DLL が持つ登録の表 (*begin から *end) の終わりに関数を足す。表は malloc の塊で、一つずつ広げる。領域が
 * 取れなければ NULL で、表は変えない。 */
OnExit __dllonexit(OnExit function, OnExit **begin, OnExit **end) {
    OnExit result = NULL;
    size_t count;
    OnExit *grown;
    lock_number(EXIT_LOCK1);
    count = (size_t)(*end - *begin);
    grown = (OnExit *)realloc(*begin, (count + 1) * sizeof(OnExit));
    if (grown != NULL) {
        grown[count] = function;
        *begin = grown;
        *end = grown + count + 1;
        result = function;
    }
    unlock_number(EXIT_LOCK1);
    return result;
}

/* 登録した関数を逆の順に一度ずつ呼ぶ (呼ぶ関数が登録した関数も呼ぶ)。 */
static void run_exits(void) {
    for (;;) {
        OnExit function;
        lock_number(EXIT_LOCK1);
        if (exit_count == 0) {
            unlock_number(EXIT_LOCK1);
            return;
        }
        function = exits[--exit_count];
        unlock_number(EXIT_LOCK1);
        function();
    }
}

void _cexit(void) {
    run_exits();
    flush_all();
}

void _c_exit(void) {
}

void exit(int code) {
    run_exits();
    flush_all();
    ExitProcess((DWORD)code);
}

void _exit(int code) {
    ExitProcess((DWORD)code);
}

/* 初めの環境 (_environ) から、名前を大文字と小文字を区別せずに探す。 */
static char *find_environ(const char *name) {
    size_t n;
    char **entry;
    if (name == NULL || _environ == NULL) {
        return NULL;
    }
    n = strlen(name);
    for (entry = _environ; *entry != NULL; entry++) {
        if (same_name(*entry, name, n)) {
            return *entry + n + 1;
        }
    }
    return NULL;
}

/* 環境の錠 (ENV_LOCK) を取って探す。 */
char *getenv(const char *name) {
    char *value;
    if (name == NULL) {
        invalid_parameter();
        return NULL;
    }
    lock_number(ENV_LOCK);
    value = find_environ(name);
    unlock_number(ENV_LOCK);
    return value;
}
