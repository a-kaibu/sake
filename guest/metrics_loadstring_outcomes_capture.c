/*
 * Before the first caption query, vary only the observed resource operation.
 * A single PE runs in eight fresh processes. The warm control seeds only the
 * general metric latch; its screen-size value is not printed.
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleW(const unsigned short *name);
IMPORT int WINAPI LoadStringW(HANDLE instance, unsigned int id, unsigned short *buffer, int capacity);
IMPORT int WINAPI GetSystemMetrics(int index);

#define SM_CXSCREEN 0
#define SM_CYCAPTION 4
#define SM_CXSIZE 0x1e
#define MARK 1234u

typedef struct {
    int pixels;
    DWORD error;
} Metric;

typedef struct {
    unsigned int id;
    int capacity;
} Request;

typedef struct {
    int units;
    DWORD error;
    BOOL terminated;
} Copy;

typedef struct {
    int loads;
    BOOL warm;
    Request requests[2];
} Mode;

static const Mode modes[] = {
    {0, FALSE, {{0, 0}, {0, 0}}},       // no W calls
    {2, FALSE, {{20, 32}, {21, 32}}},   // two complete neutral copies
    {1, FALSE, {{36, 7}, {0, 0}}},      // en-US, complete exact fit
    {1, FALSE, {{20, 3}, {0, 0}}},      // positive truncation
    {1, FALSE, {{20, 1}, {0, 0}}},      // room only for the terminator
    {1, FALSE, {{23, 32}, {0, 0}}},     // empty slot within a present block
    {1, FALSE, {{64, 32}, {0, 0}}},     // absent block in the same module
    {1, TRUE, {{20, 32}, {0, 0}}},      // warm general metric latch, then complete
};

static int select_mode(void) {
    const char *command = GetCommandLineA();
    const DWORD n = length(command);
    if (n < 2 || command[n - 2] != ' ' || command[n - 1] < '0' || command[n - 1] > '7') {
        return -1;
    }
    return command[n - 1] - '0';
}

static Metric metric(int index) {
    Metric row;
    SetLastError(MARK);
    row.pixels = GetSystemMetrics(index);
    row.error = GetLastError();
    return row;
}

static Copy copy(HANDLE module, Request request) {
    unsigned short buffer[32];
    for (int i = 0; i < request.capacity; ++i) {
        buffer[i] = 0xffffu;
    }
    Copy row;
    SetLastError(MARK);
    row.units = LoadStringW(module, request.id, buffer, request.capacity);
    row.error = GetLastError();
    row.terminated = row.units >= 0 && row.units < request.capacity && buffer[row.units] == 0;
    return row;
}

void entry(void) {
    const int selected = select_mode();
    HANDLE module = GetModuleHandleW(NULL);
    if (selected < 0 || module == NULL) {
        ExitProcess(21);
        return;
    }
    const Mode *mode = &modes[selected];
    Metric seed = {0, 0};
    if (mode->warm) {
        seed = metric(SM_CXSCREEN);
    }
    Copy loads[2];
    for (int i = 0; i < mode->loads; ++i) {
        loads[i] = copy(module, mode->requests[i]);
    }
    const Metric caption_first = metric(SM_CYCAPTION);
    const Metric caption_repeat = metric(SM_CYCAPTION);
    const Metric size_first = metric(SM_CXSIZE);
    const Metric size_repeat = metric(SM_CXSIZE);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("mode", (DWORD)selected);
    if (mode->warm) {
        line("seed.ok", (DWORD)(seed.pixels > 0));
        line("seed.last_error", seed.error);
    }
    if (mode->loads > 0) {
        line("w1.units", (DWORD)loads[0].units);
        line("w1.last_error", loads[0].error);
        line("w1.terminated", (DWORD)loads[0].terminated);
    }
    if (mode->loads > 1) {
        line("w2.units", (DWORD)loads[1].units);
        line("w2.last_error", loads[1].error);
        line("w2.terminated", (DWORD)loads[1].terminated);
    }
    line("caption_first.pixels", (DWORD)caption_first.pixels);
    line("caption_first.last_error", caption_first.error);
    line("caption_repeat.pixels", (DWORD)caption_repeat.pixels);
    line("caption_repeat.last_error", caption_repeat.error);
    line("size_first.pixels", (DWORD)size_first.pixels);
    line("size_first.last_error", size_first.error);
    line("size_repeat.pixels", (DWORD)size_repeat.pixels);
    line("size_repeat.last_error", size_repeat.error);
    ExitProcess(42);
}
