/*
 * 録音の装置 (waveIn・midiIn) の無い機械の答えを測るゲスト。
 */
#include "winmm.h"
#include "out.h"

typedef void *HIN;
typedef struct {
    char *data;
    DWORD buffer_length;
    DWORD bytes_recorded;
    DWORD_PTR user;
    DWORD flags;
    DWORD loops;
    void *next;
    DWORD_PTR reserved;
    DWORD offset;
    DWORD_PTR more[8];
} HEADER;

IMPORT UINT WINAPI waveInGetNumDevs(void);
IMPORT MMRESULT WINAPI waveInGetDevCapsA(DWORD_PTR device, void *caps, UINT size);
IMPORT MMRESULT WINAPI waveInGetDevCapsW(DWORD_PTR device, void *caps, UINT size);
IMPORT MMRESULT WINAPI waveInOpen(HIN *handle, UINT device, const WAVEFORMATEX *format, DWORD_PTR callback, DWORD_PTR instance, DWORD flags);
IMPORT MMRESULT WINAPI waveInClose(HIN handle);
IMPORT MMRESULT WINAPI waveInPrepareHeader(HIN handle, HEADER *header, UINT size);
IMPORT MMRESULT WINAPI waveInUnprepareHeader(HIN handle, HEADER *header, UINT size);
IMPORT MMRESULT WINAPI waveInAddBuffer(HIN handle, HEADER *header, UINT size);
IMPORT MMRESULT WINAPI waveInStart(HIN handle);
IMPORT MMRESULT WINAPI waveInStop(HIN handle);
IMPORT MMRESULT WINAPI waveInReset(HIN handle);
IMPORT DWORD WINAPI waveInMessage(HIN handle, UINT message, DWORD_PTR first, DWORD_PTR second);
IMPORT MMRESULT WINAPI waveInGetPosition(HIN handle, void *time, UINT size);
IMPORT MMRESULT WINAPI waveInGetID(HIN handle, UINT *device);
IMPORT UINT WINAPI midiInGetNumDevs(void);
IMPORT MMRESULT WINAPI midiInGetDevCapsA(DWORD_PTR device, void *caps, UINT size);
IMPORT MMRESULT WINAPI midiInGetDevCapsW(DWORD_PTR device, void *caps, UINT size);
IMPORT MMRESULT WINAPI midiInOpen(HIN *handle, UINT device, DWORD_PTR callback, DWORD_PTR instance, DWORD flags);
IMPORT MMRESULT WINAPI midiInClose(HIN handle);
IMPORT MMRESULT WINAPI midiInPrepareHeader(HIN handle, HEADER *header, UINT size);
IMPORT MMRESULT WINAPI midiInUnprepareHeader(HIN handle, HEADER *header, UINT size);
IMPORT MMRESULT WINAPI midiInAddBuffer(HIN handle, HEADER *header, UINT size);
IMPORT MMRESULT WINAPI midiInStart(HIN handle);
IMPORT MMRESULT WINAPI midiInStop(HIN handle);
IMPORT MMRESULT WINAPI midiInReset(HIN handle);
IMPORT MMRESULT WINAPI midiInGetID(HIN handle, UINT *device);
IMPORT DWORD WINAPI midiInMessage(HIN handle, UINT message, DWORD_PTR first, DWORD_PTR second);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

static unsigned char caps[128];
static char buffer[64];
static HEADER header;
static WAVEFORMATEX format = {1, 1, 8000, 8000, 1, 8, 0};
static WAVEFORMATEX broken = {1, 0, 0, 0, 0, 0, 0};

#define CALL(label, call)                                                                                                \
    do {                                                                                                                 \
        DWORD result;                                                                                                    \
        SetLastError(1234);                                                                                              \
        result = (DWORD)(call);                                                                                          \
        put(label);                                                                                                      \
        put(" result=");                                                                                                 \
        put_hex(result);                                                                                                 \
        put(" error=");                                                                                                  \
        put_hex(GetLastError());                                                                                         \
        put("\r\n");                                                                                                     \
    } while (0)

static DWORD first_word(void) {
    return (DWORD)caps[0] | ((DWORD)caps[1] << 8) | ((DWORD)caps[2] << 16) | ((DWORD)caps[3] << 24);
}

static void fill(void) {
    DWORD i;
    for (i = 0; i < sizeof caps; i++) {
        caps[i] = 0xCC;
    }
    for (i = 0; i < sizeof header; i++) {
        ((unsigned char *)&header)[i] = 0;
    }
    header.data = buffer;
    header.buffer_length = sizeof buffer;
}

/* 文字列の終わりの後は Windows の側の作業域の残りで、毎回違う。 */
static void mask_name(DWORD start, DWORD end, DWORD width, DWORD size) {
    DWORD i, ended = 0;
    for (i = start; i + width <= end && i < size; i += width) {
        if (ended) {
            caps[i] = 0xAA;
            if (width == 2 && i + 1 < size) {
                caps[i + 1] = 0xAA;
            }
        }
        if (caps[i] == 0 && caps[i + width - 1] == 0) {
            ended = 1;
        }
    }
}

static void mask_reserved(DWORD at, DWORD size) {
    if (at + 2 <= size) {
        caps[at] = 0xAA;
        caps[at + 1] = 0xAA;
    }
}

static void variants(void) {
    static const DWORD ids[] = {0, 0xFFFFFFFFu};
    HIN handle;
    DWORD i;
    for (i = 0; i < 2; i++) {
        line("variant.id", ids[i]);
        handle = (HIN)(DWORD_PTR)0x55;
        CALL("  wave.query.null-out", waveInOpen(NULL, ids[i], &format, 0, 0, 1));
        CALL("  wave.query.null-format", waveInOpen(&handle, ids[i], NULL, 0, 0, 1));
        line("  handle", (DWORD)(DWORD_PTR)handle);
        CALL("  wave.flags.200", waveInOpen(&handle, ids[i], &format, 0, 0, 0x200u));
        CALL("  wave.flags.mapped", waveInOpen(&handle, ids[i], &format, 0, 0, 4));
        CALL("  wave.event", waveInOpen(&handle, ids[i], &format, 0x7777, 0, CALLBACK_EVENT));
        CALL("  wave.null-out.null-format", waveInOpen(NULL, ids[i], NULL, 0, 0, 0));
        CALL("  wave.bad-window.null-format", waveInOpen(&handle, ids[i], NULL, 0x7777, 0, CALLBACK_WINDOW));
        handle = (HIN)(DWORD_PTR)0x55;
        CALL("  wave.query", waveInOpen(&handle, ids[i], &format, 0, 0, 1));
        line("  handle", (DWORD)(DWORD_PTR)handle);
        handle = (HIN)(DWORD_PTR)0x55;
        CALL("  wave.bad-window", waveInOpen(&handle, ids[i], &format, 0x7777, 0, CALLBACK_WINDOW));
        line("  handle", (DWORD)(DWORD_PTR)handle);
        CALL("  midi.flags.200", midiInOpen(&handle, ids[i], 0, 0, 0x200u));
        CALL("  midi.event", midiInOpen(&handle, ids[i], 0x7777, 0, CALLBACK_EVENT));
        CALL("  midi.io-status", midiInOpen(&handle, ids[i], 0, 0, 0x20u));
    }
}

static void dump(const char *label, DWORD size) {
    DWORD i;
    put(label);
    put(" bytes=");
    for (i = 0; i < size; i++) {
        put_hex(caps[i]);
        put(" ");
    }
    put("\r\n");
}

static void mapper(void) {
    static const DWORD sizes[] = {0, 2, 4, 6, 8, 40, 44, 48, 52, 76, 80, 100};
    DWORD i;
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        line("size", sizes[i]);
        fill();
        CALL("  wave.a", waveInGetDevCapsA(0xFFFFFFFFu, caps, sizes[i]));
        mask_name(8, 40, 1, sizes[i]);
        mask_reserved(46, sizes[i]);
        dump("  a", 104);
        fill();
        CALL("  wave.w", waveInGetDevCapsW(0xFFFFFFFFu, caps, sizes[i]));
        mask_name(8, 72, 2, sizes[i]);
        mask_reserved(78, sizes[i]);
        dump("  w", 104);
    }
    CALL("mapper.null.a", waveInGetDevCapsA(0xFFFFFFFFu, NULL, 48));
    CALL("mapper.null.w", waveInGetDevCapsW(0xFFFFFFFFu, NULL, 80));
    CALL("mapper.null.size0", waveInGetDevCapsA(0xFFFFFFFFu, NULL, 0));
}

static void prepared(void) {
    static const DWORD values[] = {0, 0x1234};
    static const DWORD flags[] = {2, 3, 0x12};
    DWORD i, j;
    for (i = 0; i < 2; i++) {
        HIN handle = (HIN)(DWORD_PTR)values[i];
        line("prepared.handle", values[i]);
        for (j = 0; j < 3; j++) {
            fill();
            header.flags = flags[j];
            line(" flags", flags[j]);
            CALL("  wave.prepare", waveInPrepareHeader(handle, &header, 32));
            line("  after", header.flags);
            header.flags = flags[j];
            CALL("  wave.unprepare", waveInUnprepareHeader(handle, &header, 32));
            line("  after", header.flags);
            header.flags = flags[j];
            CALL("  wave.add", waveInAddBuffer(handle, &header, 32));
            line("  after", header.flags);
            header.flags = flags[j];
            CALL("  midi.prepare", midiInPrepareHeader(handle, &header, 64));
            line("  after", header.flags);
            header.flags = flags[j];
            CALL("  midi.unprepare", midiInUnprepareHeader(handle, &header, 64));
            line("  after", header.flags);
            header.flags = flags[j];
            CALL("  midi.add", midiInAddBuffer(handle, &header, 64));
            line("  after", header.flags);
        }
        fill();
        CALL("  wave.unprepare.null", waveInUnprepareHeader(handle, NULL, 32));
        CALL("  wave.unprepare.small", waveInUnprepareHeader(handle, &header, 4));
        CALL("  wave.add.null", waveInAddBuffer(handle, NULL, 32));
        CALL("  wave.add.small", waveInAddBuffer(handle, &header, 4));
        CALL("  midi.prepare.null", midiInPrepareHeader(handle, NULL, 64));
        CALL("  midi.prepare.small", midiInPrepareHeader(handle, &header, 4));
        CALL("  midi.unprepare.null", midiInUnprepareHeader(handle, NULL, 64));
        CALL("  midi.unprepare.small", midiInUnprepareHeader(handle, &header, 4));
        CALL("  midi.add.null", midiInAddBuffer(handle, NULL, 64));
        CALL("  midi.add.small", midiInAddBuffer(handle, &header, 4));
        CALL("  wave.position.null", waveInGetPosition(handle, NULL, 12));
        CALL("  wave.position.small", waveInGetPosition(handle, caps, 0));
        CALL("  wave.id.null", waveInGetID(handle, NULL));
        CALL("  wave.message.0", waveInMessage(handle, 0, 0, 0));
        CALL("  midi.message.0", midiInMessage(handle, 0, 0, 0));
    }
}

#define SIX(size, count)                                                                          \
    do {                                                                                            \
        CALL("  wave.prepare", waveInPrepareHeader(handle, &header, size));                         \
        CALL("  wave.unprepare", waveInUnprepareHeader(handle, &header, size));                     \
        CALL("  wave.add", waveInAddBuffer(handle, &header, size));                                 \
        CALL("  midi.prepare", midiInPrepareHeader(handle, &header, count));                        \
        CALL("  midi.unprepare", midiInUnprepareHeader(handle, &header, count));                    \
        CALL("  midi.add", midiInAddBuffer(handle, &header, count));                                \
        line("  after", header.flags);                                                              \
    } while (0)

static void bits(void) {
    static const DWORD sizes[] = {0, 8, 16, 17, 20, 31, 33, 63, 65, 120};
    static const DWORD flags[] = {1, 4, 8, 0x10, 0x20, 0x11, 0x0E, 0x100, 0x80000000u};
    HIN handle = (HIN)(DWORD_PTR)0x1234;
    DWORD i;
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        fill();
        line("bits.size", sizes[i]);
        SIX(sizes[i], sizes[i]);
    }
    for (i = 0; i < sizeof flags / sizeof flags[0]; i++) {
        fill();
        header.flags = flags[i];
        line("bits.flags", flags[i]);
        SIX(32, 64);
    }
}

static void three(DWORD (*call)(HIN, HEADER *, UINT, DWORD), DWORD size) {
    DWORD i;
    DWORD flags = header.flags;
    for (i = 0; i < 3; i++) {
        header.flags = flags;
        put(" ");
        put_hex(call((HIN)(DWORD_PTR)0x1234, &header, size, i));
    }
    put("\r\n");
}

static DWORD wave_call(HIN handle, HEADER *at, UINT size, DWORD which) {
    return which == 0 ? waveInPrepareHeader(handle, at, size) : which == 1 ? waveInUnprepareHeader(handle, at, size) : waveInAddBuffer(handle, at, size);
}

static DWORD midi_call(HIN handle, HEADER *at, UINT size, DWORD which) {
    return which == 0 ? midiInPrepareHeader(handle, at, size) : which == 1 ? midiInUnprepareHeader(handle, at, size) : midiInAddBuffer(handle, at, size);
}

static void matrix(void) {
    static const DWORD high[] = {0x40, 0x80, 0x200, 0x10000, 0x40000000u};
    DWORD i, flags;
    for (i = 0; i < 64 + sizeof high / sizeof high[0]; i++) {
        flags = i < 64 ? i : high[i - 64];
        line("matrix", flags);
        fill();
        header.flags = flags;
        put(" wave");
        three(wave_call, 32);
        fill();
        header.flags = flags;
        put(" midi");
        three(midi_call, 64);
    }
    for (i = 21; i < 31; i++) {
        fill();
        line("midi.size", i);
        put(" midi");
        three(midi_call, i);
    }
}

static void devcaps(void) {
    static const DWORD ids[] = {0, 0xFFFFFFFFu, 1};
    DWORD i;
    for (i = 0; i < 3; i++) {
        fill();
        line("id", ids[i]);
        CALL("  wave.a", waveInGetDevCapsA(ids[i], caps, 48));
        CALL("  wave.w", waveInGetDevCapsW(ids[i], caps, 80));
        CALL("  midi.a", midiInGetDevCapsA(ids[i], caps, 44));
        CALL("  midi.w", midiInGetDevCapsW(ids[i], caps, 76));
        line("  caps", first_word());
    }
    CALL("wave.null", waveInGetDevCapsA(0, NULL, 48));
    CALL("wave.size0", waveInGetDevCapsA(0, caps, 0));
    CALL("midi.null", midiInGetDevCapsA(0, NULL, 44));
    CALL("midi.size0", midiInGetDevCapsA(0, caps, 0));
}

static void opening(void) {
    static const DWORD ids[] = {0, 0xFFFFFFFFu, 1};
    HIN handle;
    DWORD i;
    waveInOpen(&handle, 0, &format, 0x7777, 0, CALLBACK_WINDOW);
    for (i = 0; i < 3; i++) {
        handle = (HIN)(DWORD_PTR)0x55;
        line("open.id", ids[i]);
        CALL("  wave", waveInOpen(&handle, ids[i], &format, 0, 0, 0));
        line("  handle", (DWORD)(DWORD_PTR)handle);
        CALL("  wave.query", waveInOpen(&handle, ids[i], &format, 0, 0, 1));
        CALL("  wave.broken", waveInOpen(&handle, ids[i], &broken, 0, 0, 0));
        CALL("  wave.null-format", waveInOpen(&handle, ids[i], NULL, 0, 0, 0));
        CALL("  wave.null-out", waveInOpen(NULL, ids[i], &format, 0, 0, 0));
        CALL("  wave.bad-flags", waveInOpen(&handle, ids[i], &format, 0, 0, 0x40000000u));
        CALL("  wave.bad-window", waveInOpen(&handle, ids[i], &format, 0x7777, 0, CALLBACK_WINDOW));
        handle = (HIN)(DWORD_PTR)0x55;
        CALL("  midi", midiInOpen(&handle, ids[i], 0, 0, 0));
        line("  handle", (DWORD)(DWORD_PTR)handle);
        CALL("  midi.null-out", midiInOpen(NULL, ids[i], 0, 0, 0));
        CALL("  midi.bad-flags", midiInOpen(&handle, ids[i], 0, 0, 0x40000000u));
        CALL("  midi.bad-window", midiInOpen(&handle, ids[i], 0x7777, 0, CALLBACK_WINDOW));
    }
}

static void handles(void) {
    static const DWORD values[] = {0, 0x1234};
    DWORD i;
    for (i = 0; i < 2; i++) {
        HIN handle = (HIN)(DWORD_PTR)values[i];
        UINT id = 9;
        fill();
        line("handle", values[i]);
        CALL("  wave.close", waveInClose(handle));
        CALL("  wave.prepare", waveInPrepareHeader(handle, &header, 32));
        CALL("  wave.prepare.null", waveInPrepareHeader(handle, NULL, 32));
        CALL("  wave.prepare.small", waveInPrepareHeader(handle, &header, 4));
        CALL("  wave.unprepare", waveInUnprepareHeader(handle, &header, 32));
        CALL("  wave.add", waveInAddBuffer(handle, &header, 32));
        CALL("  wave.start", waveInStart(handle));
        CALL("  wave.stop", waveInStop(handle));
        CALL("  wave.reset", waveInReset(handle));
        CALL("  wave.message", waveInMessage(handle, 0x7000, 0, 0));
        CALL("  wave.position", waveInGetPosition(handle, caps, 12));
        CALL("  wave.id", waveInGetID(handle, &id));
        line("  id", id);
        CALL("  midi.close", midiInClose(handle));
        CALL("  midi.prepare", midiInPrepareHeader(handle, &header, 64));
        CALL("  midi.unprepare", midiInUnprepareHeader(handle, &header, 64));
        CALL("  midi.add", midiInAddBuffer(handle, &header, 64));
        CALL("  midi.start", midiInStart(handle));
        CALL("  midi.stop", midiInStop(handle));
        CALL("  midi.reset", midiInReset(handle));
        CALL("  midi.message", midiInMessage(handle, 0x7000, 0, 0));
        line("  flags", header.flags);
    }
}

static void opened(const char *label, DWORD result_unused, HIN handle) {
    (void)result_unused;
    line(label, (DWORD)(DWORD_PTR)handle);
}

#define OPEN(label, call)                                                                                          \
    do {                                                                                                             \
        handle = (HIN)(DWORD_PTR)0x55;                                                                              \
        CALL(label, call);                                                                                           \
        opened("    handle", 0, handle);                                                                             \
    } while (0)

static void order(void) {
    static const DWORD ids[] = {0, 0xFFFFFFFFu};
    HIN handle;
    UINT id = 9;
    DWORD i, bit;
    for (i = 0; i < 2; i++) {
        line("order.id", ids[i]);
        OPEN("  wave.flags.200", waveInOpen(&handle, ids[i], &format, 0, 0, 0x200u));
        OPEN("  wave.window.flags", waveInOpen(&handle, ids[i], &format, 0x7777, 0, CALLBACK_WINDOW | 0x200u));
        OPEN("  wave.flags.null-format", waveInOpen(&handle, ids[i], NULL, 0, 0, 0x200u));
        OPEN("  wave.mapped.null-format", waveInOpen(&handle, ids[i], NULL, 0, 0, 4));
        OPEN("  wave.null-format", waveInOpen(&handle, ids[i], NULL, 0, 0, 0));
        OPEN("  wave.flags.null-out", waveInOpen(NULL, ids[i], &format, 0, 0, 0x200u));
        OPEN("  midi.flags.null-out", midiInOpen(NULL, ids[i], 0, 0, 0x200u));
        OPEN("  midi.flags.200", midiInOpen(&handle, ids[i], 0, 0, 0x200u));
        OPEN("  midi.window.flags", midiInOpen(&handle, ids[i], 0x7777, 0, CALLBACK_WINDOW | 0x200u));
        OPEN("  midi.window", midiInOpen(&handle, ids[i], 0x7777, 0, CALLBACK_WINDOW));
    }
    for (bit = 0; bit < 32; bit++) {
        if (bit >= 16 && bit <= 18) {
            continue;
        }
        line("bit", bit);
        OPEN("  wave", waveInOpen(&handle, 0, &format, 0, 0, 1u << bit));
        OPEN("  midi", midiInOpen(&handle, 0, 0, 0, 1u << bit));
    }
    CALL("midi.id", midiInGetID((HIN)(DWORD_PTR)0x1234, &id));
    CALL("midi.id.null", midiInGetID((HIN)(DWORD_PTR)0x1234, NULL));
    line("  id", id);
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    CALL("wave.count", waveInGetNumDevs());
    CALL("midi.count", midiInGetNumDevs());
    devcaps();
    opening();
    handles();
    mapper();
    prepared();
    variants();
    bits();
    matrix();
    order();
    ExitProcess(42);
}
