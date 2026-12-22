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
static int app_type;
static void *user_matherr;

/* atexit・_onexit で登録した関数 (登録の順)。exit と _cexit が逆の順に呼ぶ。 */
typedef void(__cdecl *Exit)(void);
static Exit *exits;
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

static int startup_start(void) {
    _acmdln = (char *)GetCommandLineA();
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

/* Windows の msvcrt のコマンド行の分け方。実行ファイルの名前は、引用の外の空白かタブまでで、" は
 * 引用を切り替えるだけで写さない (\ を特別に扱わない。"C:\x"y は C:\xy)。引数は空白とタブで区切り、2n 個の \ と " は n 個の
 * \ と引用の切り替え、2n+1 個の \ と " は n 個の \ と文字の "。引用の中の "" は文字の " を一つ置いて
 * 引用を終える。argv と文字を一つの塊に置き、引数の数を返す。マルチバイトの先頭バイトを区別しない
 * (先頭バイトの表は docs/plan.md の「msvcrt のマルチバイト」で入る)。 */
static void split(const char *text, char **argv, char *args, int *count, size_t *chars) {
    const char *p = text;
    int inquote;
    int copy;
    unsigned int slashes;
    *count = 1;
    *chars = 0;
    if (argv != NULL) {
        *argv++ = args;
    }
    {
        char c;
        inquote = 0;
        do {
            if (*p == '"') {
                inquote = !inquote;
                c = *p++;
                continue;
            }
            ++*chars;
            if (args != NULL) {
                *args++ = *p;
            }
            c = *p++;
        } while (c != 0 && (inquote || (c != ' ' && c != '\t')));
        if (c == 0) {
            p--;
        } else if (args != NULL) {
            *(args - 1) = 0;
        }
    }
    inquote = 0;
    for (;;) {
        while (*p == ' ' || *p == '\t') {
            ++p;
        }
        if (*p == 0) {
            break;
        }
        if (argv != NULL) {
            *argv++ = args;
        }
        ++*count;
        for (;;) {
            copy = 1;
            slashes = 0;
            while (*p == '\\') {
                ++p;
                ++slashes;
            }
            if (*p == '"') {
                if (slashes % 2 == 0) {
                    if (inquote && p[1] == '"') {
                        p++;
                    } else {
                        copy = 0;
                    }
                    inquote = !inquote;
                }
                slashes /= 2;
            }
            while (slashes-- != 0) {
                if (args != NULL) {
                    *args++ = '\\';
                }
                ++*chars;
            }
            if (*p == 0 || (!inquote && (*p == ' ' || *p == '\t'))) {
                break;
            }
            if (copy) {
                if (args != NULL) {
                    *args++ = *p;
                }
                ++*chars;
            }
            ++p;
        }
        if (args != NULL) {
            *args++ = 0;
        }
        ++*chars;
    }
    if (argv != NULL) {
        *argv = NULL;
    }
}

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
    split(text, NULL, NULL, &count, &chars);
    block = (char **)allocate((size_t)(count + 1) * sizeof(char *) + chars);
    if (block == NULL) {
        return -1;
    }
    split(text, block, (char *)(block + count + 1), &count, &chars);
    __argc = count;
    __argv = block;
    *argc = __argc;
    *argv = __argv;
    *env = _environ;
    return 0;
}

typedef void(__cdecl *Init)(void);

void _initterm(Init *begin, Init *end) {
    for (; begin < end; begin++) {
        if (*begin != NULL) {
            (**begin)();
        }
    }
}

typedef int(__cdecl *OnExit)(void);

/* 関数を登録する。領域が取れなければ NULL。 */
OnExit _onexit(OnExit function) {
    OnExit result = function;
    lock_number(EXIT_LOCK1);
    if (exit_count == exit_room) {
        size_t room = exit_room == 0 ? 32 : exit_room * 2;
        Exit *grown = (Exit *)allocate(room * sizeof(Exit));
        if (grown == NULL) {
            result = NULL;
        } else {
            if (exits != NULL) {
                memcpy(grown, exits, exit_count * sizeof(Exit));
                free(exits);
            }
            exits = grown;
            exit_room = room;
        }
    }
    if (result != NULL) {
        exits[exit_count++] = (Exit)function;
    }
    unlock_number(EXIT_LOCK1);
    return result;
}

int atexit(Exit function) {
    return _onexit((OnExit)function) == NULL ? -1 : 0;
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
        Exit function;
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
