/*
 * 後始末から漏れた C++ の例外の縦断シナリオ (msvcrt.dll の terminate): 巻き戻しの後始末が例外を投げると terminate が呼ばれ、
 * プロセスが終わる。C++ として翻訳する (guests.toml の cxx)。標準エラーと終了コードも Windows 実機と比べる。
 */
extern "C" {
#include "out.h"
#include "crt.h"
}
#include "cxxlink.h"

struct Throwing {
    ~Throwing() noexcept(false) {
        put("drop\r\n");
        throw 2;
    }
};

__declspec(noinline) static void toss(void) {
    Throwing local;
    throw 1;
}

extern "C" __declspec(noreturn) void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    __set_app_type(1);
    try {
        toss();
    } catch (int value) {
        line("caught", (DWORD)value);
    }
    put("after\r\n");
    ExitProcess(42);
}
