/*
 * DirectDraw の EnumDisplayModes の呼び返しの下に残るスタックの語 (体験版 4025)。体験版の呼び返しは DEVMODEA をスタックに置いて
 * dmSize を書かないので、dmSize は呼び返しの入口の ESP の 0x90 下に残った語になる。
 *
 * 呼ぶ前に、使う所より下のスタックを 0xA5 で塗る。呼び返しの入口で、手続きが何も積まないうちに ESP の下の 0x100 バイトを写す。
 *
 * - slot.steady: 一度の列挙の間、0x90 下の語がどの呼び返しでも同じだったか。
 *   語そのものは実行ごとに変わる (808 では exe の最初の実行が 0、次からが 0x20。CI の Windows では五回に一回、dmFields に届く
 *   0x27 以上になった) ので書かない。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "ddraw.h"

typedef void *HMODULE;
IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE mod, const char *name);

#define WORDS 64u
#define PAINT 0xA5A5A5A5u

static DWORD below[WORDS];
static DWORD count;
static DWORD moved;
static DWORD kept;

static HRESULT WINAPI seen(void *desc, void *context) {
    DWORD slot = below[WORDS - 0x24];
    (void)desc;
    (void)context;
    if (count != 0 && slot != kept) {
        moved++;
    }
    kept = slot;
    count++;
    return 1;
}

/* below[i] = ESP の (WORDS - i) 語下。 */
static __attribute__((naked)) void enter(void) {
    __asm__(
        "movl $-64, %%ecx\n"
        "1: movl (%%esp,%%ecx,4), %%eax\n"
        "movl %%eax, %c0+256(,%%ecx,4)\n"
        "incl %%ecx\n"
        "jnz 1b\n"
        "jmp %P1\n"
        :
        : "i"(below), "i"(seen));
}

static __attribute__((noinline)) void paint(void) {
    volatile DWORD area[768];
    DWORD i;
    for (i = 0; i < 768; i++) {
        area[i] = PAINT;
    }
}

static __attribute__((noinline)) void ask(const char *name, DD *device, DWORD flags) {
    HRESULT result;
    count = 0;
    moved = 0;
    paint();
    result = device->vtbl->enum_display_modes(device, flags, NULL, NULL, enter);
    put(name);
    put("\r\n");
    line("  result", (DWORD)result);
    line("  modes", count != 0);
    line("  slot.steady", moved == 0);
}

void entry(void) {
    HRESULT(WINAPI * create)(GUID *, void **, void *);
    DD *device = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddstack: start\r\n");
    create = (void *)GetProcAddress(LoadLibraryA("ddraw.dll"), "DirectDrawCreate");
    line("create", (DWORD)create(NULL, (void **)&device, NULL));
    line("level", (DWORD)device->vtbl->set_cooperative_level(device, NULL, 8));
    ask("first", device, 1);
    ask("again", device, 1);
    ask("plain", device, 0);
    put("ddstack: exit\r\n");
    ExitProcess(42);
}
