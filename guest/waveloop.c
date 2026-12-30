/*
 * waveOut の繰り返し再生 (WHDR_BEGINLOOP・WHDR_ENDLOOP・dwLoops) と waveOutBreakLoop。
 *
 * 100 ミリ秒のバッファを送り、返った順と、初めの送信 (empty.endless は再生の再開) からの時間を 100 ミリ秒単位で書く。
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

static void submit(int count) {
    int i;
    for (i = 0; i < count; i++) {
        line("  write", waveOutWrite(wave, &headers[i], sizeof headers[i]));
    }
}

/* `limit` ミリ秒まで返った順と時刻を記録する。`breaking` が 0 でなければ、その時刻に繰り返しを抜ける。 */
static void observe(int count, DWORD start, DWORD limit, DWORD breaking) {
    int i, done = 0, seen[4] = {0, 0, 0, 0};
    DWORD now;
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

static void scene(const char *name, int count, const DWORD *flags, const DWORD *loops, DWORD limit, DWORD breaking) {
    int i;
    DWORD start;
    put(name);
    put("\r\n");
    open_wave();
    for (i = 0; i < count; i++) {
        prepare(i, flags[i], loops[i]);
    }
    start = timeGetTime();
    submit(count);
    observe(count, start, limit, breaking);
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

/* 長さの無いバッファの、回数の多い繰り返し。再生中に二つ目を送ると、送信が繰り返しの処理に
 * 待たされ、最初に完了を調べる時点で数十秒たっていることがある。両方とも一時停止中に送る。 */
static void empty(void) {
    static const DWORD NONE[] = {BEGIN | END, 0};
    const DWORD limit = 500;
    int i;
    DWORD start;
    put("empty.endless\r\n");
    open_wave();
    for (i = 0; i < 2; i++) {
        prepare(i, NONE[i], 0xFFFFFFFFu);
    }
    headers[0].buffer_length = 0;
    if (waveOutPause(wave) != 0) {
        ExitProcess(1);
    }
    submit(2);
    start = timeGetTime();
    if (waveOutRestart(wave) != 0 || timeGetTime() - start >= limit) {
        ExitProcess(1);
    }
    observe(2, start, limit, 0);
}

void entry(void) {
    static const DWORD PAIR[] = {BEGIN | END, 0, 0, 0}, THREE[] = {3, 0, 0, 0}, ZERO[] = {0, 0, 0, 0}, ONE[] = {1, 0, 0, 0};
    static const DWORD SPLIT[] = {BEGIN, END, 0, 0}, SPLIT_LOOPS[] = {3, 0, 0, 0}, END_LOOPS[] = {0, 3, 0, 0};
    static const DWORD MIDDLE[] = {0, BEGIN, END, 0}, MIDDLE_LOOPS[] = {0, 2, 0, 0};
    static const DWORD ENDLESS[] = {0xFFFFFFFFu, 0, 0, 0}, LONG[] = {50, 0, 0, 0};
    static const DWORD ONLY_END[] = {0, END, 0, 0}, ONLY_BEGIN[] = {BEGIN, 0, 0, 0};
    static const DWORD NESTED[] = {BEGIN, BEGIN, END, 0}, NESTED_LOOPS[] = {2, 3, 0, 0};
    static const DWORD TWICE[] = {BEGIN | END, BEGIN | END, 0, 0}, TWICE_LOOPS[] = {2, 3, 0, 0};
    static const DWORD NONE[] = {0, 0, 0, 0};

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("waveloop: start\r\n");
    scene("one.three", 1, PAIR, THREE, 2000, 0);
    scene("one.zero", 1, PAIR, ZERO, 1000, 0);
    scene("one.one", 1, PAIR, ONE, 1000, 0);
    scene("pair.begin", 2, SPLIT, SPLIT_LOOPS, 2000, 0);
    scene("pair.endloops", 2, SPLIT, END_LOOPS, 2000, 0);
    scene("four.middle", 4, MIDDLE, MIDDLE_LOOPS, 2000, 0);
    scene("endless", 2, PAIR, ENDLESS, 950, 0); /* 位置が区画の境に当たらない時刻に読む */
    scene("break.one", 2, PAIR, LONG, 1500, 250);
    scene("break.pair", 3, SPLIT, LONG, 1500, 250);
    scene("break.early", 3, MIDDLE, LONG, 1000, 50);
    scene("only.end", 3, ONLY_END, THREE, 1500, 0);
    scene("only.begin", 3, ONLY_BEGIN, THREE, 1500, 0);
    scene("only.begin.break", 2, ONLY_BEGIN, THREE, 1500, 250);
    scene("nested", 4, NESTED, NESTED_LOOPS, 3000, 0);
    scene("twice", 3, TWICE, TWICE_LOOPS, 2000, 0);
    scene("noloop.break", 2, NONE, ZERO, 1000, 50);

    paused();
    late();
    empty();
    put("break.closed\r\n");
    open_wave();
    line("  idle", waveOutBreakLoop(wave));
    waveOutClose(wave);
    line("  closed", waveOutBreakLoop(wave));
    line("  null", waveOutBreakLoop(0));
    put("waveloop: end\r\n");
    ExitProcess(42);
}
