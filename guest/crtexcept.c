/*
 * __try と起動の部品の縦断シナリオ (msvcrt.dll の _except_handler3・_XcptFilter・__dllonexit・__p___initenv・_controlfp・
 * _isatty・_get_osfhandle):
 *
 * - __except の式の三つの答え、内側から外側への順、__finally の順と、正常に抜けたかの印。
 * - __finally の中で起きた例外を、同じ関数と外の関数の __except で受けること。残りの
 *   __finally も抜けること。
 * - _XcptFilter: 合図の関数が無いとき・SIG_IGN・関数のあるときの答えと、関数が SIG_DFL へ戻ること、浮動小数点数の番号。
 *   未処理の例外の関数は呼ばない。
 * - __dllonexit は表を一つずつ広げる。
 * - _controlfp の読み書きと、x87 と SSE の制御語。
 * - 標準の番号と開いたファイルの _isatty・_get_osfhandle と、開いていない番号の errno。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "crt.h"

IMPORT void WINAPI RaiseException(DWORD code, DWORD flags, DWORD count, const DWORD *arguments);
IMPORT int _XcptFilter(DWORD code, void *pointers);
typedef int(__cdecl *OnExit)(void);
IMPORT OnExit __dllonexit(OnExit function, OnExit **begin, OnExit **end);
IMPORT char ***__p___initenv(void);
IMPORT unsigned int _controlfp(unsigned int value, unsigned int mask);
IMPORT int _isatty(int fd);
IMPORT int _get_osfhandle(int fd);
IMPORT void *WINAPI EncodePointer(void *pointer);

#define NO_ERRNO 77

static void say(const char *what, int value) {
    fprintf(stdout, "%s=%x\n", what, value);
}

static int answer(const char *what, int value) {
    say(what, value);
    return value;
}

static void toss(DWORD code) {
    RaiseException(code, 0, 0, NULL);
    say("continued", (int)code);
}

/* 翻訳器は、__try の中では関数の呼び出しだけが例外を起こすと見る。 */
__declspec(noinline) static void poke(volatile int *at) {
    *at = 5;
}

static int fix(void **pointers, int *fixed) {
    const DWORD *record = (const DWORD *)pointers[0];
    say("fix.code", (int)record[0]);
    say("fix.write", (int)record[5]);
    say("fix.address", (int)record[6]);
    *fixed = 1;
    return 0;
}

static void answers(void) {
    int fixed = 0;
    __try {
        toss(0xE0000001u);
        say("answers.resumed", 1);
        __try {
            toss(0xE0000002u);
        } __except (answer("answers.inner", 0)) {
            say("answers.wrong", 0);
        }
    } __except (_exception_code() == 0xE0000001u ? answer("answers.outer", -1) : answer("answers.outer", 1)) {
        say("answers.code", (int)_exception_code());
    }
    __try {
        poke((volatile int *)0x10);
    } __except (fix((void **)_exception_info(), &fixed) + 1) {
        say("answers.fixed", fixed);
    }
}

__declspec(noinline) static void finals(DWORD code) {
    __try {
        __try {
            if (code != 0) {
                toss(code);
            }
        } __finally {
            say("finals.inner", _abnormal_termination());
        }
    } __finally {
        say("finals.outer", _abnormal_termination());
    }
    say("finals.after", 0);
}

static void ordered(void) {
    finals(0);
    __try {
        finals(0xE0000003u);
    } __except (answer("ordered.filter", 1)) {
        say("ordered.caught", (int)_exception_code());
    }
}

/* __finally の中の例外を、同じ関数の外側の __except で受ける。 */
__declspec(noinline) static void inside_same(void) {
    __try {
        __try {
            toss(0xE0000004u);
        } __finally {
            say("same.finally", _abnormal_termination());
            toss(0xE0000005u);
        }
    } __except (answer("same.filter", (int)_exception_code()) != 0) {
        say("same.caught", (int)_exception_code());
    }
    say("same.after", 0);
}

__declspec(noinline) static void inside_final(void) {
    __try {
        __try {
            toss(0xE0000006u);
        } __finally {
            say("other.inner", _abnormal_termination());
            toss(0xE0000007u);
        }
    } __finally {
        say("other.outer", _abnormal_termination());
    }
}

static void inside_other(void) {
    __try {
        inside_final();
    } __except (answer("other.filter", (int)_exception_code()) != 0) {
        say("other.caught", (int)_exception_code());
    }
    say("other.after", 0);
}

/* 外側の __except へ抜ける途中の __finally が、間の __except の受ける例外を起こす。 */
__declspec(noinline) static void crossed(void) {
    __try {
        __try {
            __try {
                __try {
                    toss(0xE0000008u);
                } __finally {
                    say("crossed.deep", _abnormal_termination());
                    toss(0xE0000009u);
                }
            } __except (answer("crossed.filter", _exception_code() == 0xE0000009u)) {
                say("crossed.caught", (int)_exception_code());
            }
            say("crossed.between", 0);
        } __finally {
            say("crossed.finally", _abnormal_termination());
        }
        say("crossed.normal", 0);
    } __except (answer("crossed.outer", 1)) {
        say("crossed.last", (int)_exception_code());
    }
    say("crossed.after", 0);
}

static void __cdecl on_signal(int number, int detail) {
    say("signal.number", number);
    if (number == 8) {
        say("signal.detail", detail);
    }
}

static int filter_signal(void *pointers) {
    static const DWORD codes[] = {0xC0000005u, 0xC000001Du, 0xC0000096u, 0xC000008Du, 0xC000008Eu, 0xC000008Fu,
                                  0xC0000090u, 0xC0000091u, 0xC0000092u, 0xC0000093u, 0xC0000094u, 0xC0000095u,
                                  0x80000003u, 0xE06D7363u};
    static const int numbers[] = {11, 4, 8};
    int i;
    int n;
    for (i = 0; i < (int)(sizeof codes / sizeof codes[0]); i++) {
        say("filter.code", (int)codes[i]);
        say("filter.default", _XcptFilter(codes[i], pointers));
        for (n = 0; n < 3; n++) {
            signal(numbers[n], (void(__cdecl *)(int))1);
        }
        say("filter.ignored", _XcptFilter(codes[i], pointers));
        for (n = 0; n < 3; n++) {
            signal(numbers[n], (void(__cdecl *)(int))(void *)on_signal);
        }
        say("filter.handled", _XcptFilter(codes[i], pointers));
        for (n = 0; n < 3; n++) {
            say("filter.left", signal(numbers[n], (void(__cdecl *)(int))0) != 0);
        }
    }
    /* SIGILL の関数は、不正な命令と特権命令の例外で別々に外れる。raise は特権命令の方を外さない。 */
    signal(4, (void(__cdecl *)(int))(void *)on_signal);
    say("filter.first", _XcptFilter(0xC0000096u, pointers));
    say("filter.second", _XcptFilter(0xC0000096u, pointers));
    say("filter.other", _XcptFilter(0xC000001Du, pointers));
    signal(4, (void(__cdecl *)(int))(void *)on_signal);
    say("filter.raise", raise(4));
    say("filter.privileged", _XcptFilter(0xC0000096u, pointers));
    return 1;
}

static LONG WINAPI on_top(void *pointers) {
    (void)pointers;
    say("top", 0);
    return -1;
}

IMPORT void *WINAPI SetUnhandledExceptionFilter(void *filter);

static int broken(void *pointers) {
    const DWORD *record = *(const DWORD *const *)pointers;
    say("raised.code", (int)record[0]);
    say("raised.at", record[3] == (DWORD)EncodePointer(NULL));
    return 1;
}

/* raise は、SIGILL と SIGSEGV の関数の所に、SIG_DFL でなく隠した NULL (EncodePointer) を残す。 */
static void raised(void) {
    static const struct {
        int number;
        DWORD code;
    } signals[] = {{4, 0xC000001Du}, {11, 0xC0000005u}, {8, 0xC000008Du}};
    int i;
    for (i = 0; i < (int)(sizeof signals / sizeof signals[0]); i++) {
        signal(signals[i].number, (void(__cdecl *)(int))(void *)on_signal);
        raise(signals[i].number);
        __try {
            say("raised.filter", _XcptFilter(signals[i].code, NULL));
        } __except (broken(_exception_info())) {
            say("raised.caught", signals[i].number);
        }
        signal(signals[i].number, (void(__cdecl *)(int))(void *)on_signal);
        raise(signals[i].number);
        say("raised.old", (void *)signal(signals[i].number, (void(__cdecl *)(int))0) == EncodePointer(NULL));
        say("raised.reset", (int)signal(signals[i].number, (void(__cdecl *)(int))0));
    }
}

static void filters(void) {
    __try {
        toss(0xE000000Au);
    } __except (filter_signal(_exception_info())) {
        say("filters.caught", 0);
    }
    SetUnhandledExceptionFilter((void *)on_top);
    say("filter.top", _XcptFilter(0xC0000005u, NULL));
    SetUnhandledExceptionFilter(NULL);
}

static int __cdecl first(void) {
    return 1;
}
static int __cdecl second(void) {
    return 2;
}

static void registered(void) {
    OnExit *begin = (OnExit *)malloc(sizeof(OnExit));
    OnExit *end = begin;
    say("dllonexit.first", __dllonexit(first, &begin, &end) == first);
    say("dllonexit.count", (int)(end - begin));
    say("dllonexit.second", __dllonexit(second, &begin, &end) == second);
    say("dllonexit.count", (int)(end - begin));
    say("dllonexit.kept", begin[0] == first && begin[1] == second);
    free(begin);
}

static void put_controls(unsigned short control, unsigned int sse) {
    __asm__ volatile("fldcw %0\n\tldmxcsr %1" : : "m"(control), "m"(sse));
}

static void say_controls(void) {
    unsigned short control;
    unsigned int sse;
    __asm__ volatile("fnstcw %0\n\tstmxcsr %1" : "=m"(control), "=m"(sse));
    say("control.x87", control);
    say("control.sse", (int)sse);
}

/* 今の制御語の組ごとに、読むだけ・一つの欄・全ての欄を変える。答えと、x87 と SSE の制御語を書く。 */
static void controls(void) {
    static const struct {
        unsigned short control;
        unsigned int sse;
    } starts[] = {
        {0x027F, 0x1F80}, {0x037F, 0x1F80}, {0x007F, 0x7F80}, {0x067F, 0x3F80}, {0x0A7F, 0x5F80}, {0x0E7F, 0x7F80},
        {0x017F, 0x9FC0}, {0x127F, 0x1FC0}, {0x0240, 0x0000}, {0x0241, 0x0100}, {0x0242, 0x0080}, {0x027F, 0x9FBF},
        {0xF2C0, 0xFFFF},
    };
    static const unsigned int changes[][2] = {
        {0, 0},
        {0, 0x0008001Fu},
        {0x0008001Fu, 0x0008001Fu},
        {0x00080000u, 0x00080000u},
        {0x00000015u, 0x0000001Fu},
        {0, 0x00000300u},
        {0x00000100u, 0x00000300u},
        {0x00000200u, 0x00000300u},
        {0x00000300u, 0x00000300u},
        {0x00000100u, 0x00000100u},
        {0, 0x00030000u},
        {0x00010000u, 0x00030000u},
        {0x00020000u, 0x00030000u},
        {0x00030000u, 0x00030000u},
        {0x00010000u, 0x00010000u},
        {0x00040000u, 0x00040000u},
        {0, 0x03000000u},
        {0x01000000u, 0x03000000u},
        {0x02000000u, 0x03000000u},
        {0x03000000u, 0x03000000u},
        {0xFFFFFFFFu, 0xFFFFFFFFu},
        {0, 0xFFFFFFFFu},
        {0x0009001Fu, 0xFFFFFFFFu},
    };
    int i;
    int n;
    for (i = 0; i < (int)(sizeof starts / sizeof starts[0]); i++) {
        for (n = 0; n < (int)(sizeof changes / sizeof changes[0]); n++) {
            unsigned int answer;
            put_controls(starts[i].control, starts[i].sse);
            answer = _controlfp(changes[n][0], changes[n][1]);
            say("control.answer", (int)answer);
            say_controls();
        }
    }
    put_controls(0x027F, 0x1F80);
}

static void numbers(void) {
    HANDLE file = CreateFileA("crtexcept.tmp", GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    FILE *stream;
    CloseHandle(file);
    stream = fopen("crtexcept.tmp", "rb");
    say("fd.stdout", _isatty(1));
    say("fd.stdout_handle", (HANDLE)_get_osfhandle(1) == GetStdHandle(STD_OUTPUT_HANDLE));
    say("fd.file", _isatty(_fileno(stream)));
    say("fd.file_type", (int)GetFileType((HANDLE)_get_osfhandle(_fileno(stream))));
    fclose(stream);
    DeleteFileA("crtexcept.tmp");
    *_errno() = NO_ERRNO;
    say("fd.closed", _isatty(50));
    say("fd.closed_errno", *_errno());
    *_errno() = NO_ERRNO;
    say("fd.minus", _isatty(-1));
    say("fd.minus_errno", *_errno());
    *_errno() = NO_ERRNO;
    say("fd.closed_handle", _get_osfhandle(50));
    say("fd.closed_handle_errno", *_errno());
    *_errno() = NO_ERRNO;
    say("fd.minus_handle", _get_osfhandle(-1));
    say("fd.minus_handle_errno", *_errno());
    *_errno() = NO_ERRNO;
    say("fd.minus_two_handle", _get_osfhandle(-2));
    say("fd.minus_two_handle_errno", *_errno());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    answers();
    ordered();
    inside_same();
    inside_other();
    crossed();
    filters();
    raised();
    registered();
    say("initenv", __p___initenv() == &__initenv);
    controls();
    numbers();
    fflush(stdout);
    ExitProcess(42);
}
