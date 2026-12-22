/*
 * 全ての例外を受ける C++ の関数 (/EHa) の縦断シナリオ (msvcrt.dll の __CxxFrameHandler)。C++ として翻訳する (guests.toml の
 * cxx と asynchronous)。
 *
 * - アクセス違反と RaiseException の例外が catch (...) に入り、型のある catch には入らず、後始末が呼ばれること。
 * - ブレークポイントは catch (...) に入らないこと。
 * - catch (...) の中の `throw;` が元の例外を投げ直し、外側の __except が同じ番号を見ること。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
extern "C" {
#include "out.h"
#include "crt.h"
IMPORT void WINAPI RaiseException(DWORD code, DWORD flags, DWORD count, const DWORD *arguments);
}
#include "cxxlink.h"

/* 浮動小数点数を使うオブジェクトが参照する印。 */
extern "C" int _fltused = 0;

static void say(const char *what, int value) {
    fprintf(stdout, "%s=%x\n", what, value);
}

struct Tracked {
    int id;
    explicit Tracked(int number) : id(number) {
        say("make", id);
    }
    ~Tracked() {
        say("drop", id);
    }
};

__declspec(noinline) static void fail(int how, volatile int *at) {
    Tracked local(how);
    if (how == 1) {
        *at = 1;
    } else if (how == 2) {
        RaiseException(0xE0001234u, 0, 0, static_cast<const DWORD *>(NULL));
    } else if (how == 3) {
        __debugbreak();
    }
    say("fail.none", how);
}

__declspec(noinline) static void holds(int how, bool again) {
    try {
        fail(how, static_cast<int *>(NULL));
    } catch (int value) {
        say("holds.int", value);
    } catch (...) {
        Tracked inside(how + 16);
        say("holds.all", how);
        if (again) {
            throw;
        }
    }
    say("holds.after", how);
}

static int seen(DWORD code) {
    say("seen", static_cast<int>(code));
    return 1;
}

static void guarded(int how, bool again) {
    __try {
        holds(how, again);
    } __except (seen(_exception_code())) {
        say("guarded.caught", how);
    }
}

extern "C" __declspec(noreturn) void entry(void) {
    int how;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (how = 1; how <= 3; how++) {
        guarded(how, false);
        guarded(how, true);
    }
    fflush(stdout);
    ExitProcess(42);
}
