/*
 * x64 の構造化例外処理の縦断シナリオ (7-Zip は C++ の例外で、CRT は __try を使う)。
 *
 * - __try / __except: RaiseException と 読みのアクセス違反と 0 の割り算を、フィルタが例外の番号と引数を見て受ける。
 * - __finally: 正常に抜けるときと、巻き戻しで抜けるとき。
 * - 呼んだ関数の中の例外を、外の __except が受ける (間の __finally が内から順に動く)。
 * - フィルタが続けると答える (CONTEXT の Rip を進める)。
 * - __finally の中で上げた例外を、さらに外が受ける (衝突した巻き戻し)。フィルタの中の例外 (入れ子の例外)。
 * - どれも受けない例外は、未処理の例外の関数に届いてから、例外の番号でプロセスが終わる。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned long long QWORD;
typedef struct {
    DWORD code;
    DWORD flags;
    void *record;
    void *address;
    DWORD count;
    QWORD info[15];
} RECORD;
typedef struct {
    RECORD *record;
    unsigned char *context;
} POINTERS;

IMPORT void WINAPI RaiseException(DWORD code, DWORD flags, DWORD count, const QWORD *arguments);
IMPORT void *WINAPI SetUnhandledExceptionFilter(LONG(WINAPI *filter)(POINTERS *pointers));

unsigned long _exception_code(void);
void *_exception_info(void);
int _abnormal_termination(void);

#define EXECUTE_HANDLER 1
#define CONTINUE_SEARCH 0
#define CONTINUE_EXECUTION (-1)

static volatile int zero;
static volatile DWORD *volatile nowhere;

/* フィルタ: 記録を書いて `verdict` を答える。 */
static __declspec(noinline) int report(const char *name, POINTERS *pointers, int verdict) {
    const RECORD *record = pointers->record;
    DWORD i;
    put(name);
    put(": ");
    line("code", record->code);
    line("  flags", record->flags);
    line("  count", record->count);
    for (i = 0; i < record->count && i < 4; i++) {
        line("  info", (DWORD)record->info[i]);
    }
    return verdict;
}

#define FILTER(name, verdict) report(name, (POINTERS *)_exception_info(), verdict)

/* clang は __try の中の呼び出しだけを範囲にするので、CPU の例外は呼んだ関数の中で起こす。 */
static __declspec(noinline) DWORD read_nowhere(void) {
    return *nowhere;
}

static __declspec(noinline) DWORD divide(void) {
    return (DWORD)(100 / zero);
}

/* 2 バイトの読みの命令 (8A 01) 一つ。フィルタが飛ばせば RAX は渡した値のまま。 */
static __declspec(noinline) DWORD read_skipped(DWORD value) {
    __asm__ volatile("movb (%%rcx), %%al" : "+a"(value) : "c"((QWORD)0));
    return value;
}

static __declspec(noinline) void raise_two(void) {
    const QWORD arguments[2] = {0x1234, 0x5678};
    RaiseException(0xE0001234u, 0, 2, arguments);
}

static __declspec(noinline) void inner_finally(void) {
    __try {
        raise_two();
        line("unreached", 0);
    } __finally {
        line("inner.finally", _abnormal_termination());
    }
}

static __declspec(noinline) void outer_finally(void) {
    __try {
        inner_finally();
    } __finally {
        line("outer.finally", _abnormal_termination());
    }
}

static __declspec(noinline) void quiet(void) {
    __try {
        line("quiet.body", 1);
    } __finally {
        line("quiet.finally", _abnormal_termination());
    }
}

static __declspec(noinline) void collides(void) {
    __try {
        raise_two();
    } __finally {
        line("collides.finally", _abnormal_termination());
        RaiseException(0xE0000002u, 0, 0, NULL);
    }
}

/* 一度目は例外を上げるフィルタ。上げた例外は同じ __try のフィルタにもう一度届く。 */
static __declspec(noinline) int raising(POINTERS *pointers) {
    static volatile int raised;
    report("filter", pointers, 0);
    if (!raised) {
        raised = 1;
        RaiseException(0xE0000003u, 0, 0, NULL);
    }
    return EXECUTE_HANDLER;
}

static __declspec(noinline) void raising_filter(void) {
    __try {
        raise_two();
    } __except (raising((POINTERS *)_exception_info())) {
        line("from.filter", _exception_code());
    }
}

/* アクセス違反の 2 バイトの読みの命令を飛ばすフィルタ。 */
static __declspec(noinline) int skip(POINTERS *pointers) {
    *(QWORD *)(pointers->context + 0xF8) += 2;
    return CONTINUE_EXECUTION;
}

static LONG WINAPI last(POINTERS *pointers) {
    report("unhandled", pointers, 0);
    return EXECUTE_HANDLER;
}

static __declspec(noinline) void cases(void) {
    __try {
        raise_two();
    } __except (FILTER("raise", EXECUTE_HANDLER)) {
        line("except", _exception_code());
    }

    __try {
        line("read", read_nowhere());
    } __except (FILTER("access", EXECUTE_HANDLER)) {
        line("except", _exception_code());
    }

    __try {
        line("quotient", divide());
    } __except (_exception_code() == 0xC0000094u ? EXECUTE_HANDLER : CONTINUE_SEARCH) {
        line("except", _exception_code());
    }

    quiet();

    __try {
        outer_finally();
    } __except (FILTER("nested", EXECUTE_HANDLER)) {
        line("except", _exception_code());
    }

    __try {
        line("continued", read_skipped(1));
    } __except (skip((POINTERS *)_exception_info())) {
        line("unreached", 2);
    }

    __try {
        collides();
    } __except (FILTER("collided", EXECUTE_HANDLER)) {
        line("except", _exception_code());
    }

    raising_filter();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetUnhandledExceptionFilter(last);
    cases();
    line("done", 1);
    raise_two();
    line("unreached", 3);
    ExitProcess(42);
}
