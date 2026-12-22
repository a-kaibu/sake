/*
 * EnumDisplayModes の呼び返しに入ったときのスタックポインタが、呼んだ側よりどれだけ下かを問う。体験版 4025deebff58 は呼び返しの
 * 中で DEVMODEA をスタックに置き、dmSize を書かずに ChangeDisplaySettingsA へ渡すので、深さが、読む残りの語を決める。
 *
 * - "depth.<版>.<旗>": EnumDisplayModes に入ったときのスタックポインタから、呼び返しに入ったときのスタックポインタを引いた差。
 *   EnumDisplayModes の入口は、同じ場所から同じ引数で自分の関数 (entered) を呼んで得る。
 * - "same.<版>.<旗>": 全ての呼び返しで差が同じか。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI DirectDrawCreateEx(GUID *guid, void **device, const GUID *iid, void *outer);

typedef HRESULT(WINAPI *ENUM_MODES)(void *self, DWORD flags, void *desc, void *context, void *callback);

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_DD4 = {0x9c59509a, 0x39bd, 0x11d1, {0x8c, 0x4a, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static const GUID IID_DD2 = {0xb3a6f3e0, 0x2b43, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_DD1 = {0x6c14db80, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static DWORD top __attribute__((used));
static DWORD count;
static DWORD depth;
static DWORD same;

/* 入口のスタックポインタ。C の引数のアドレスはコンパイラが置き直すことがあるので、入口の最初の命令で取る。 */
static DWORD here __attribute__((used));

static __attribute__((used)) HRESULT WINAPI seen_at(void *desc, void *context) {
    DWORD below = top - here;
    (void)desc;
    (void)context;
    if (count != 0 && below != depth) {
        same = 0;
    }
    depth = below;
    count++;
    return 1;
}

static __attribute__((naked)) HRESULT WINAPI seen(void *desc, void *context) {
    __asm__("movl %esp, _here\n\tjmp _seen_at@8");
}

static __attribute__((naked)) HRESULT WINAPI entered(void *self, DWORD flags, void *desc, void *context, void *callback) {
    __asm__("movl %esp, _top\n\txorl %eax, %eax\n\tret $20");
}

static void name(const char *what, DWORD version, DWORD flags) {
    put(what);
    put_hex(version);
    put(".");
    put_hex(flags);
}

static __attribute__((noinline)) void ask(DD *device, DWORD version, DWORD flags) {
    ENUM_MODES targets[2];
    DWORD i;
    targets[0] = entered;
    targets[1] = (ENUM_MODES)(*(void ***)device)[8];
    count = 0;
    depth = 0;
    same = 1;
    for (i = 0; i < 2; i++) {
        ((ENUM_MODES volatile *)targets)[i](device, flags, NULL, NULL, (void *)seen);
    }
    name("depth.", version, flags);
    line("", depth);
    name("same.", version, flags);
    line("", same);
}

static void both(DD *latest, const GUID *iid, DWORD version) {
    DD *device = NULL;
    if (latest->vtbl->query_interface(latest, iid, (void **)&device) != 0) {
        line("missing", version);
        return;
    }
    ask(device, version, 0);
    ask(device, version, 1);
}

void entry(void) {
    DD *latest = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&latest, &IID_DD7, NULL));
    both(latest, &IID_DD1, 1);
    both(latest, &IID_DD2, 2);
    both(latest, &IID_DD4, 4);
    both(latest, &IID_DD7, 7);
    ExitProcess(42);
}
