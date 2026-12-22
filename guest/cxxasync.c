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

/* 例外を起こす。how: 1 はアクセス違反、2 は RaiseException、3 はブレークポイント、4 は C++ の例外、5 は引数のある RaiseException。 */
static void raise_one(int how) {
    static const DWORD arguments[2] = {7, 8};
    switch (how) {
    case 1:
        *reinterpret_cast<volatile int *>(0x10) = 1;
        break;
    case 2:
        RaiseException(0xE0001234u, 0, 0, static_cast<const DWORD *>(NULL));
        break;
    case 3:
        __debugbreak();
        break;
    case 4:
        throw Tracked(0x20);
    default:
        RaiseException(0xE0005678u, 1, 2, arguments);
    }
    say("raise.returned", how);
}
/* 翻訳器に中身を見せずに呼び、呼ぶ前に関数の今の状態を書かせる。 */
static void (*volatile raising)(int) = raise_one;

__declspec(noinline) static void fail(int how) {
    Tracked local(how);
    raising(how);
}

/* again: 0 は catch の本体を最後まで動かす、1 は投げ直す、2 は本体の中の try で投げ直して受ける、3 は呼んだ関数で投げ直す、4 は投げ直しを
 * 受けた catch がまた投げ直す、5 は別の物を投げる。 */
__declspec(noinline) static void throw_again(int how) {
    Tracked local(how + 0x30);
    try {
        throw;
    } catch (int value) {
        say("again.int", value);
    }
}

__declspec(noinline) static void holds(int how, int again) {
    try {
        fail(how);
    } catch (int value) {
        say("holds.int", value);
    } catch (...) {
        Tracked inside(how + 0x10);
        say("holds.all", how);
        if (again == 1) {
            throw;
        }
        if (again == 2) {
            try {
                Tracked deep(how + 0x40);
                throw;
            } catch (...) {
                say("holds.deep", how);
            }
        }
        if (again == 3) {
            throw_again(how);
        }
        if (again == 4) {
            try {
                throw;
            } catch (...) {
                Tracked deep(how + 0x50);
                throw;
            }
        }
        if (again == 5) {
            throw Tracked(how + 0x60);
        }
    }
    say("holds.after", how);
}

static int seen(void *pointers) {
    const DWORD *record = *static_cast<const DWORD *const *>(pointers);
    DWORD i;
    say("seen.code", static_cast<int>(record[0]));
    say("seen.flags", static_cast<int>(record[1]));
    say("seen.params", static_cast<int>(record[4]));
    if (record[0] == 0xE06D7363u) {
        say("seen.magic", static_cast<int>(record[5]));
        say("seen.object", record[6] != 0 ? *reinterpret_cast<const int *>(record[6]) : -1);
        say("seen.info", record[7] != 0);
    } else {
        for (i = 0; i < record[4]; i++) {
            say("seen.param", static_cast<int>(record[5 + i]));
        }
    }
    return 1;
}

static void guarded(int how, int again) {
    say("guarded.how", how);
    say("guarded.again", again);
    __try {
        holds(how, again);
    } __except (seen(_exception_info())) {
        say("guarded.caught", how);
    }
}

/* 後始末のある関数を、__except が直に巻き戻す。 */
static void direct(int how) {
    say("direct.how", how);
    __try {
        fail(how);
    } __except (seen(_exception_info())) {
        say("direct.caught", how);
    }
}

/* 受けている例外が無いときの投げ直し。 */
static void empty(void) {
    __try {
        throw_again(0);
    } __except (seen(_exception_info())) {
        say("empty.caught", 0);
    }
}

extern "C" __declspec(noreturn) void entry(void) {
    int how;
    int again;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (how = 1; how <= 5; how++) {
        direct(how);
        for (again = 0; again <= 5; again++) {
            guarded(how, again);
        }
    }
    empty();
    fflush(stdout);
    ExitProcess(42);
}
