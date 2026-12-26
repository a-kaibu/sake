/*
 * C++ の例外の縦断シナリオ (msvcrt.dll の _CxxThrowException・__CxxFrameHandler)。C++ として翻訳する (guests.toml の cxx)。
 *
 * - 値・参照・指針・基底・仮想基底・catch (...) での受け取りと、写し・片付けの順と回数。
 * - 修飾 (const) の合わない catch を飛ばすこと、内側から順に探すこと。
 * - 巻き戻しで呼ばれる後始末の順、入れ子の try、catch の中の try、catch の中から別の例外を投げること。
 * - `throw;` の投げ直し (同じ関数の外側へ、呼び出し元へ、呼んだ関数の中から、catch の中で受け直すこと)。
 * - 投げた物が片付くのは、受けた catch を抜けた時。
 * - アクセス違反は C++ だけの関数 (/EHsc) の catch (...) に入らず、後始末も呼ばないこと。
 *
 * sake では sake の msvcrt.dll、Windows 実機では OS の msvcrt.dll を使い、標準出力と終了コードを比べる。
 */
extern "C" {
#include "out.h"
#include "crt.h"
}
#include "cxxlink.h"

/* 型の名札の関数の呼び方と飾りつきの名前は、x86 と x64 で違う。 */
#ifdef _WIN64
#define METHOD
#define TYPE_INFO_DESTROY "??1type_info@@UEAA@XZ"
#else
#define METHOD __thiscall
#define TYPE_INFO_DESTROY "??1type_info@@UAE@XZ"
#endif
extern "C" __declspec(dllimport) void METHOD type_info_destroy(void *self) __asm__(TYPE_INFO_DESTROY);
typedef void *(METHOD *TypeInfoDelete)(void *self, unsigned int flags);

/* 浮動小数点数を使うオブジェクトが参照する印。 */
extern "C" int _fltused = 0;

static int alive;

static void say(const char *what, int value) {
    fprintf(stdout, "%s=%d alive=%d\n", what, value, alive);
}

/* 作る・写す・片付けるたびに書く物。 */
struct Tracked {
    int id;
    explicit Tracked(int number) : id(number) {
        alive++;
        say("make", id);
    }
    Tracked(const Tracked &from) : id(from.id + 100) {
        alive++;
        say("copy", id);
    }
    ~Tracked() {
        alive--;
        say("drop", id);
    }
};

struct Left {
    int left;
    Left() : left(11) {
    }
};
struct Right {
    int right;
    Right() : right(22) {
    }
};
struct Both : Left, Right {
    int own;
    Both() : own(33) {
    }
};
struct Shared {
    int shared;
    Shared() : shared(44) {
    }
    Shared(const Shared &from) : shared(from.shared + 1) {
    }
};
struct Virtual : virtual Shared {
    int own;
    Virtual() : own(55) {
    }
    Virtual(const Virtual &from) : Shared(from), own(from.own + 1) {
    }
};

__declspec(noinline) static void toss(int which) {
    Tracked local(which);
    switch (which) {
    case 1:
        throw 7;
    case 2:
        throw Tracked(20);
    case 3:
        throw Both();
    case 4: {
        static Both held;
        throw &held;
    }
    case 5:
        throw Virtual();
    case 6: {
        static const Both held;
        throw &held;
    }
    case 7:
        throw "text";
    case 8:
        throw 2.5;
    default:
        say("toss.none", which);
    }
}

static void kinds(void) {
    int which;
    for (which = 1; which <= 9; which++) {
        try {
            toss(which);
            say("kinds.returned", which);
        } catch (int value) {
            say("kinds.int", value);
        } catch (Tracked value) {
            say("kinds.tracked", value.id);
        } catch (Right &value) {
            say("kinds.right", value.right);
        } catch (Right *value) {
            say("kinds.right_pointer", value->right);
        } catch (Shared value) {
            say("kinds.shared", value.shared);
        } catch (const Left *value) {
            say("kinds.const_left_pointer", value->left);
        } catch (const char *value) {
            say("kinds.text", value[0]);
        } catch (...) {
            say("kinds.other", which);
        }
        say("kinds.after", which);
    }
}

static void null_pointer(void) {
    try {
        throw static_cast<Both *>(NULL);
    } catch (Right *value) {
        say("null.right", value == NULL);
    }
}

/* 参照で受けた基底の書き換えが、投げ直した先でも見えること。 */
static void rethrown(void) {
    try {
        try {
            Tracked outer(1);
            throw Tracked(2);
        } catch (Tracked &value) {
            value.id = 5;
            say("rethrown.first", value.id);
            throw;
        }
    } catch (Tracked &value) {
        say("rethrown.second", value.id);
    }
    say("rethrown.after", 0);
}

__declspec(noinline) static void throw_again(void) {
    Tracked local(3);
    throw;
}

__declspec(noinline) static void inner_function(void) {
    try {
        throw Tracked(4);
    } catch (Tracked &value) {
        Tracked beside(6);
        say("again.inner", value.id);
        throw_again();
    }
}

static void across(void) {
    try {
        inner_function();
    } catch (Tracked &value) {
        say("again.outer", value.id);
    }
    try {
        try {
            throw Tracked(8);
        } catch (Tracked &value) {
            try {
                throw;
            } catch (Tracked &same) {
                say("again.same", &same == &value);
            }
            say("again.kept", value.id);
        }
    } catch (...) {
        say("again.wrong", 0);
    }
    say("again.after", 0);
}

/* 投げ直しを受けた catch の投げ直しを、外側の catch が受ける。 */
static void twice(void) {
    try {
        try {
            throw Tracked(9);
        } catch (Tracked &value) {
            Tracked beside(10);
            try {
                throw;
            } catch (Tracked &same) {
                say("twice.same", &same == &value);
                same.id = 11;
                throw;
            }
        }
    } catch (Tracked &value) {
        say("twice.last", value.id);
    }
    say("twice.after", 0);
}

static void replaced(void) {
    try {
        Tracked first(30);
        try {
            Tracked second(31);
            throw Tracked(32);
        } catch (Tracked &value) {
            Tracked third(33);
            say("replaced.first", value.id);
            throw 9;
        }
    } catch (int value) {
        say("replaced.second", value);
    }
    say("replaced.after", 0);
}

static void nested(void) {
    int i;
    for (i = 0; i < 3; i++) {
        try {
            try {
                Tracked first(40 + i);
                if (i == 0) {
                    throw 1;
                }
                if (i == 1) {
                    throw 2u;
                }
                throw 'c';
            } catch (int value) {
                Tracked inside(50);
                try {
                    Tracked deep(51);
                    throw 'd';
                } catch (char other) {
                    say("nested.deep", other + value);
                }
                say("nested.int", value);
            }
        } catch (unsigned int value) {
            say("nested.unsigned", (int)value);
        } catch (...) {
            say("nested.all", i);
        }
    }
}

/* catch の中の break・continue・return は、続ける所が違う。 */
static int leaves(int how) {
    int turns = 0;
    for (;;) {
        turns++;
        try {
            throw how;
        } catch (int value) {
            Tracked inside(60 + value);
            if (value == 0) {
                break;
            }
            if (value == 1 && turns < 3) {
                continue;
            }
            return turns + 100;
        }
    }
    return turns;
}

__declspec(noinline) static void touch(volatile int *at) {
    Tracked local(70);
    *at = 1;
}

__declspec(noinline) static void cxx_only(volatile int *at) {
    Tracked local(71);
    try {
        touch(at);
    } catch (...) {
        say("fault.caught", 0);
    }
}

static int seen(DWORD code) {
    say("fault.code", code == 0xC0000005u);
    return 1;
}

static void faults(void) {
    __try {
        cxx_only(static_cast<int *>(NULL));
    } __except (seen(_exception_code())) {
        say("fault.after", 0);
    }
}

/* 型の名札を片付ける関数と、仮想関数の表を通した解放。 */
static void type_names(void) {
    void **name = static_cast<void **>(malloc(32));
    void *before;
    name[0] = name;
    name[1] = NULL;
    name[2] = NULL;
    type_info_destroy(name);
    say("typeinfo.vftable", name[0] != name && name[0] != NULL);
    say("typeinfo.name", name[1] == NULL);
    before = name[0];
    name[0] = name;
    say("typeinfo.returned", (*static_cast<TypeInfoDelete *>(before))(name, 0) == name);
    say("typeinfo.restored", name[0] == before);
    say("typeinfo.deleted", (*static_cast<TypeInfoDelete *>(before))(name, 1) == name);
}

static int cxx_code(DWORD code, void *pointers) {
    /* EXCEPTION_RECORD の引数の数と最初の引数の位置は、番地の幅で決まる。 */
    const DWORD *record = *static_cast<const DWORD *const *>(pointers);
    const unsigned int count = (8 + 2 * sizeof(void *)) / sizeof(DWORD);
    const unsigned int first = sizeof(void *) == 8 ? 8 : count + 1;
    say("filter.code", code == 0xE06D7363u);
    say("filter.flags", static_cast<int>(record[1]));
    say("filter.params", static_cast<int>(record[count]));
    say("filter.magic", static_cast<int>(record[first]));
    return 1;
}

/* C++ の例外を __except で受けると、投げた物も片付けるか。 */
static void filtered(void) {
    __try {
        toss(2);
    } __except (cxx_code(_exception_code(), _exception_info())) {
        say("filter.after", 0);
    }
}

extern "C" __declspec(noreturn) void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("start", 0);
    kinds();
    null_pointer();
    rethrown();
    across();
    twice();
    replaced();
    nested();
    say("leaves.break", leaves(0));
    say("leaves.continue", leaves(1));
    say("leaves.return", leaves(2));
    faults();
    filtered();
    type_names();
    say("end", 0);
    fflush(stdout);
    ExitProcess(42);
}
