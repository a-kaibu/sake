/*
 * waveOut の繰り返し再生 (WHDR_BEGINLOOP・WHDR_ENDLOOP・dwLoops) と waveOutBreakLoop。
 *
 * 100 ミリ秒のバッファを送り、バッファが返った順と、初めの送信からの時間 (100 ミリ秒の単位に丸めた数) を書く。
 */
#include "winmm.h"
#include "out.h"

IMPORT MMRESULT WINAPI waveOutBreakLoop(HWAVEOUT wave);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT DWORD WINAPI timeGetTime(void);

#define BEGIN 4u
#define END 8u
#define FRAMES 800
#define BYTES (FRAMES * 2)

static short samples[4][FRAMES];
static WAVEHDR headers[4];
static HWAVEOUT wave;

static void open_wave(void) {
    WAVEFORMATEX format;
    format.format_tag = 1;
    format.channels = 1;
    format.samples_per_sec = 8000;
    format.avg_bytes_per_sec = 16000;
    format.block_align = 2;
    format.bits_per_sample = 16;
    format.size = 0;
    line("  open", waveOutOpen(&wave, 0xFFFFFFFFu, &format, 0, 0, 0));
}

static void prepare(int i, DWORD flags, DWORD loops) {
    headers[i].data = (char *)samples[i];
    headers[i].buffer_length = BYTES;
    headers[i].bytes_recorded = 0;
    headers[i].user = 0;
    headers[i].flags = 0;
    headers[i].loops = 0;
    headers[i].next = 0;
    headers[i].reserved = 0;
    waveOutPrepareHeader(wave, &headers[i], sizeof headers[i]);
    headers[i].flags |= flags;
    headers[i].loops = loops;
}

static DWORD position(void) {
    MMTIME time;
    time.type = 4; /* TIME_BYTES */
    waveOutGetPosition(wave, &time, sizeof time);
    return time.value;
}

/* `count` 個を送り、`limit` ミリ秒まで返った順と時刻を記録する。`breaking` が 0 でなければ、その時刻に繰り返しを抜ける。 */
static __attribute__((unused)) void run(int count, DWORD limit, DWORD breaking) {
    int i, done = 0, seen[4] = {0, 0, 0, 0};
    DWORD start, now;
    start = timeGetTime();
    for (i = 0; i < count; i++) {
        line("  write", waveOutWrite(wave, &headers[i], sizeof headers[i]));
    }
    for (;;) {
        now = timeGetTime() - start;
        if (breaking != 0 && now >= breaking) {
            line("  break", waveOutBreakLoop(wave));
            breaking = 0;
        }
        for (i = 0; i < count; i++) {
            if (!seen[i] && (headers[i].flags & 1) != 0) {
                seen[i] = 1;
                done++;
                line("  done", (DWORD)i);
                line("    at", (now + 50) / 100);
                line("    flags", headers[i].flags);
                line("    loops", headers[i].loops);
            }
        }
        if (done == count || now >= limit) {
            break;
        }
        Sleep(5);
    }
    line("  done.count", (DWORD)done);
    line("  position", position() / BYTES);
    line("  reset", waveOutReset(wave));
    for (i = 0; i < count; i++) {
        line("  flags", headers[i].flags);
        waveOutUnprepareHeader(wave, &headers[i], sizeof headers[i]);
    }
    waveOutClose(wave);
}

static __attribute__((unused)) void scene(const char *name, int count, const DWORD *flags, const DWORD *loops, DWORD limit, DWORD breaking) {
    int i;
    put(name);
    put("\r\n");
    open_wave();
    for (i = 0; i < count; i++) {
        prepare(i, flags[i], loops[i]);
    }
    run(count, limit, breaking);
}

static short long_samples[4][3200 * 2];

/* 400 ミリ秒のバッファを繰り返し、`at` ミリ秒で抜けて、返った時間を 10 ミリ秒の単位で書く。 */
static void breaking_at(DWORD at, int paired) {
    int i, count = paired ? 3 : 2, seen[3] = {0, 0, 0}, done = 0, broken = 0;
    DWORD start, now;
    put("break.at ");
    put_hex(at);
    put(paired ? " pair\r\n" : " one\r\n");
    open_wave();
    for (i = 0; i < count; i++) {
        prepare(i, 0, 50);
        headers[i].data = (char *)long_samples[i];
        headers[i].buffer_length = 6400;
        headers[i].flags = 0;
        waveOutPrepareHeader(wave, &headers[i], sizeof headers[i]);
        headers[i].loops = 50;
    }
    headers[0].flags |= paired ? BEGIN : BEGIN | END;
    if (paired) {
        headers[1].flags |= END;
    }
    start = timeGetTime();
    for (i = 0; i < count; i++) {
        waveOutWrite(wave, &headers[i], sizeof headers[i]);
    }
    for (;;) {
        now = timeGetTime() - start;
        if (!broken && now >= at) {
            waveOutBreakLoop(wave);
            broken = 1;
        }
        for (i = 0; i < count; i++) {
            if (!seen[i] && (headers[i].flags & 1) != 0) {
                seen[i] = 1;
                done++;
                line("  done", (DWORD)i);
                line("    at400", (now + 100) / 400);
            }
        }
        if (done == count || now >= 4000) {
            break;
        }
        Sleep(2);
    }
    line("  position", position() / 6400);
    waveOutReset(wave);
    for (i = 0; i < count; i++) {
        waveOutUnprepareHeader(wave, &headers[i], sizeof headers[i]);
    }
    waveOutClose(wave);
}

/* 一時停止の間に送って抜ける。 */
static void paused(void) {
    static const DWORD PAIR[] = {BEGIN | END, 0}, LOOPS[] = {3, 0};
    int i;
    put("paused.break\r\n");
    open_wave();
    waveOutPause(wave);
    for (i = 0; i < 2; i++) {
        prepare(i, PAIR[i], LOOPS[i]);
        waveOutWrite(wave, &headers[i], sizeof headers[i]);
    }
    line("  break", waveOutBreakLoop(wave));
    waveOutRestart(wave);
    Sleep(1000);
    line("  position", position() / BYTES);
    waveOutReset(wave);
    for (i = 0; i < 2; i++) {
        waveOutUnprepareHeader(wave, &headers[i], sizeof headers[i]);
    }
    waveOutClose(wave);
}

/* 繰り返しの終わりを後から送る。 */
static void late(void) {
    DWORD start, now;
    int i, seen[2] = {0, 0};
    put("late.end\r\n");
    open_wave();
    prepare(0, BEGIN, 3);
    prepare(1, END, 0);
    start = timeGetTime();
    waveOutWrite(wave, &headers[0], sizeof headers[0]);
    Sleep(300);
    line("  position", position() / BYTES);
    line("  done0", headers[0].flags & 1);
    waveOutWrite(wave, &headers[1], sizeof headers[1]);
    for (;;) {
        now = timeGetTime() - start;
        for (i = 0; i < 2; i++) {
            if (!seen[i] && (headers[i].flags & 1) != 0) {
                seen[i] = 1;
                line("  done", (DWORD)i);
                line("    at", (now + 50) / 100);
            }
        }
        if ((seen[0] && seen[1]) || now >= 2000) {
            break;
        }
        Sleep(5);
    }
    line("  position", position() / BYTES);
    waveOutReset(wave);
    for (i = 0; i < 2; i++) {
        waveOutUnprepareHeader(wave, &headers[i], sizeof headers[i]);
    }
    waveOutClose(wave);
}

void entry(void) {
    static const DWORD OFFSETS[] = {500, 600, 700, 740, 760, 770, 780, 790};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("waveloop: start\r\n");
    for (i = 0; i < sizeof OFFSETS / sizeof OFFSETS[0]; i++) {
        breaking_at(OFFSETS[i], 0);
    }
    breaking_at(760, 1);
    breaking_at(1180, 1);
    paused();
    late();
    put("waveloop: end\r\n");
    ExitProcess(42);
}
