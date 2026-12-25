/*
 * bcrypt の乱数: BCryptOpenAlgorithmProvider("RNG")・BCryptGenRandom・BCryptCloseAlgorithmProvider。
 *
 * 各行の終わりに `=NTSTATUS` と、変わったときの最後のエラー (`!値`) を書く。乱数の中身は書かず、変わったかだけを書く。
 */
#include "row.h"

typedef long NTSTATUS;
typedef unsigned short WORD;
typedef void *HMODULE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

typedef NTSTATUS(WINAPI *Open)(void **algorithm, const WORD *name, const WORD *implementation, DWORD flags);
typedef NTSTATUS(WINAPI *Close)(void *algorithm, DWORD flags);
typedef NTSTATUS(WINAPI *Random)(void *algorithm, unsigned char *buffer, DWORD length, DWORD flags);

static Open open_algorithm;
static Close close_algorithm;
static Random random_bytes;

static const WORD RNG_NAME[] = {'R', 'N', 'G', 0};
static const WORD RNG_LOWER[] = {'r', 'n', 'g', 0};
static const WORD EMPTY_NAME[] = {0};
static const WORD PRIMITIVE[] = {'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'P', 'r', 'i', 'm', 'i', 't', 'i', 'v', 'e', ' ', 'P', 'r', 'o', 'v', 'i', 'd', 'e', 'r', 0};
static const WORD RNG_MIXED[] = {'R', 'n', 'g', 0};
static const WORD PRIMITIVE_LOWER[] = {'m', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'p', 'r', 'i', 'm', 'i', 't', 'i', 'v', 'e', ' ', 'p', 'r', 'o', 'v', 'i', 'd', 'e', 'r', 0};

static unsigned char buffer[64];

static void answer(NTSTATUS status) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)status);
    add_error(error);
}

static void *opened(const char *name, const WORD *algorithm, const WORD *implementation, DWORD flags, int no_out) {
    void *handle = (void *)0x7777;
    add_text(name);
    SetLastError(MARK);
    NTSTATUS status = open_algorithm(no_out ? NULL : &handle, algorithm, implementation, flags);
    answer(status);
    add(' ');
    add(handle == NULL ? '0' : handle == (void *)0x7777 ? 'u' : 'h');
    finish();
    return handle;
}

static void draw(const char *name, void *algorithm, int no_buffer, DWORD length, DWORD flags) {
    for (int at = 0; at < 64; at++) {
        buffer[at] = 0x5A;
    }
    add_text(name);
    SetLastError(MARK);
    answer(random_bytes(algorithm, no_buffer ? NULL : buffer, length, flags));
    int changed = 0;
    for (int at = 0; at < 64; at++) {
        changed += buffer[at] != 0x5A;
    }
    add(' ');
    add_text(changed == 0 ? "same" : (DWORD)changed + 8 >= length && (DWORD)changed <= length ? "filled" : "other");
    finish();
}

static void closed(const char *name, void *algorithm, DWORD flags) {
    add_text(name);
    SetLastError(MARK);
    answer(close_algorithm(algorithm, flags));
    finish();
}

static char kind(NTSTATUS status) {
    return status == 0 ? 'o' : (DWORD)status == 0xC000000Du ? 'p' : (DWORD)status == 0xC0000008u ? 'h' : '?';
}

/* 旗の 32 ビットを一つずつ。 */
static void flag_sweep(void) {
    add_text("flags.open ");
    for (int bit = 0; bit < 32; bit++) {
        void *handle = NULL;
        NTSTATUS status = open_algorithm(&handle, RNG_NAME, NULL, 1u << bit);
        add(kind(status));
        if (status == 0) {
            close_algorithm(handle, 0);
        }
    }
    finish();
    add_text("flags.close ");
    for (int bit = 0; bit < 32; bit++) {
        void *handle = NULL;
        open_algorithm(&handle, RNG_NAME, NULL, 0);
        NTSTATUS status = close_algorithm(handle, 1u << bit);
        add(kind(status));
        if (status != 0) {
            close_algorithm(handle, 0);
        }
    }
    finish();
    void *rng = NULL;
    open_algorithm(&rng, RNG_NAME, NULL, 0);
    add_text("flags.handle ");
    for (int bit = 0; bit < 32; bit++) {
        add(kind(random_bytes(rng, buffer, 8, 1u << bit)));
    }
    finish();
    add_text("flags.preferred ");
    for (int bit = 0; bit < 32; bit++) {
        add(kind(random_bytes(NULL, buffer, 8, 2u | (1u << bit))));
    }
    finish();
    add_text("flags.none ");
    for (int bit = 0; bit < 32; bit++) {
        add(kind(random_bytes(NULL, buffer, 8, 1u << bit)));
    }
    finish();
    close_algorithm(rng, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bcryptrng: start\r\n");
    SetLastError(MARK);
    HMODULE bcrypt = LoadLibraryA("bcrypt.dll");
    DWORD left = GetLastError();
    add_text("module=");
    add(bcrypt != NULL ? '1' : '0');
    add_error(left);
    finish();
    open_algorithm = (Open)GetProcAddress(bcrypt, "BCryptOpenAlgorithmProvider");
    close_algorithm = (Close)GetProcAddress(bcrypt, "BCryptCloseAlgorithmProvider");
    random_bytes = (Random)GetProcAddress(bcrypt, "BCryptGenRandom");

    void *rng = opened("open.rng", RNG_NAME, NULL, 0, 0);
    opened("open.lower", RNG_LOWER, NULL, 0, 0);
    void *named = opened("open.provider", RNG_NAME, PRIMITIVE, 0, 0);
    opened("open.empty", EMPTY_NAME, NULL, 0, 0);
    opened("open.null.name", NULL, NULL, 0, 0);
    opened("open.null.out", RNG_NAME, NULL, 0, 1);
    opened("open.flags.bad", RNG_NAME, NULL, 0x80000000u, 0);
    opened("open.flags.hmac", RNG_NAME, NULL, 0x8, 0);
    opened("open.flags.reusable", RNG_NAME, NULL, 0x20, 0);

    opened("open.mixed", RNG_MIXED, NULL, 0, 0);
    opened("open.provider.lower", RNG_NAME, PRIMITIVE_LOWER, 0, 0);
    opened("open.provider.empty", RNG_NAME, EMPTY_NAME, 0, 0);

    draw("handle", rng, 0, 32, 0);
    draw("handle.again", rng, 0, 32, 0);
    draw("handle.provider", named, 0, 16, 0);
    draw("handle.entropy", rng, 0, 16, 1);
    draw("handle.preferred", rng, 0, 16, 2);
    draw("handle.zero", rng, 0, 0, 0);
    draw("handle.null", rng, 1, 16, 0);
    draw("handle.null.zero", rng, 1, 0, 0);
    draw("handle.flag4", rng, 0, 16, 4);
    draw("none", NULL, 0, 16, 0);
    draw("preferred", NULL, 0, 32, 2);
    draw("preferred.entropy", NULL, 0, 16, 3);
    draw("preferred.zero", NULL, 0, 0, 2);
    draw("preferred.null", NULL, 1, 16, 2);
    draw("preferred.null.zero", NULL, 1, 0, 2);
    draw("preferred.flag4", NULL, 0, 16, 6);
    draw("entropy.only", NULL, 0, 16, 1);

    draw("none.null", NULL, 1, 16, 0);
    draw("none.flag4", NULL, 0, 16, 4);
    draw("handle.null.flag4", rng, 1, 16, 4);
    draw("handle.large", rng, 0, 64, 0);

    closed("close.null", NULL, 0);
    closed("close.flags", rng, 1);
    closed("close.rng", rng, 0);
    closed("close.provider", named, 0);
    draw("closed.handle", rng, 0, 16, 0);
    flag_sweep();
    put("bcryptrng: end\r\n");
    ExitProcess(42);
}
