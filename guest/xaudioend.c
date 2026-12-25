/*
 * XAudio2 (2.9) の、知らせの中の操作・止めたエンジンでの掃き出し・掃き出しの知らせの中の追加・1024 標本の拍・主の声を壊した後を確かめる
 * ゲスト。行の読み方は guest/xaudiopass.h。
 */
#include "xaudiopass.h"

static void plain_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 40000, 0, 0, 0, 0, 255, 1);
        start(0);
    }
}
static void remake_master(DWORD channels, DWORD rate) {
    if (master != NULL) {
        CALL(master, 18, F0)(master);
    }
    master = NULL;
    CALL(engine, 7, F7)(engine, (DWORD)&master, channels, rate, 0, 0, 0, 6);
}

/* 掃き出しの知らせの中で足す。止まった声と鳴っている声。 */
static void refill_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 400, 0, 0, 0, 0, 0, 1);
        submit(0, 0, 400, 0, 0, 0, 0, 0, 2);
        flush(0);
    }
    if (at == 3) {
        start(0);
    }
    if (at == 5) {
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 3);
        submit(0, 0, 400, 0, 0, 0, 0, 0, 1);
        submit(0, 0, 400, 0, 0, 0, 0, 0, 2);
    }
    if (at == 6) {
        flush(0);
    }
}
static void refill_seen(char kind, DWORD voice, DWORD value) {
    (void)voice;
    if (kind == 'e' && value == 1) {
        submit(0, 0, 400, 0, 0, 0, 0, 0, 9);
    }
}
/* 声の知らせの中の、止める・掃き出す・比・繰り返しを抜ける・足す。 */
static void inside_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 200, 0, 0, 0, 0, 0, 1);
        submit(0, 0, 4 * 200, 0, 0, 0, 0, 0, 2);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 3);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 4);
        start(0);
    }
    if (at == 4) {
        start(0);
    }
    if (at == 6) {
        submit(0, 0x40, 4 * 100, 0, 0, 0, 10, 255, 5);
    }
}
static DWORD loops_seen;
static void inside_seen(char kind, DWORD voice, DWORD value) {
    (void)voice;
    if (kind == 'b' && value == 2) {
        result(stop(0, 0));
        result(flush(0));
        look(0);
    }
    if (kind == 'P' && step == 5) {
        ratio(0, 2.0f);
    }
    if (kind == 'l' && value == 5) {
        loops_seen++;
        if (loops_seen == 3) {
            result(CALL(voices[0], 24, F1)(voices[0], 0));
        }
    }
    if (kind == 'S') {
        submit(0, 0, 400, 0, 0, 0, 0, 0, 6);
        CALL(voices[0], 23, F0)(voices[0]);
    }
}
/* 拍の始めの知らせの中の掃き出しと停止、流れの終わりの印を付ける相手。 */
static void marks_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 100, 0, 0, 0, 0, 2, 1);
        CALL(voices[0], 23, F0)(voices[0]);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 2);
        start(0);
    }
    if (at == 3) {
        CALL(voices[0], 23, F0)(voices[0]);
        submit(0, 0, 4 * 300, 0, 0, 0, 0, 0, 3);
    }
    if (at == 5) {
        submit(0, 0, 4 * 300, 0, 0, 0, 0, 0, 4);
        submit(0, 0, 4 * 300, 0, 0, 0, 0, 0, 5);
    }
    if (at == 7) {
        submit(0, 0, 4 * 300, 0, 0, 0, 0, 0, 7);
        submit(0, 0, 4 * 300, 0, 0, 0, 0, 0, 8);
    }
}
static void marks_seen(char kind, DWORD voice, DWORD value) {
    (void)voice;
    (void)value;
    if (kind == 'P' && step == 6) {
        flush(0);
    }
    if (kind == 'P' && step == 8) {
        stop(0, 0);
        flush(0);
    }
}
/* 周波数の低い声が、直前の標本を持ったまま尽きる・足す・流れが終わる。 */
static void hold_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 1000, 0, 200, 0, 0, 0, 1);
        start(0);
    }
    if (at == 3) {
        submit(0, 0x40, 4 * 100, 0, 0, 0, 0, 0, 2);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 3);
    }
    if (at == 6) {
        ratio(0, 0.37f);
    }
    if (at == 8) {
        flush(0);
        stop(0, 0);
    }
    if (at == 9) {
        flush(0);
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 4);
    }
    if (at == 11) {
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 5);
        start(0);
    }
}
/* 他の声の知らせの中から見た状態。 */
static void others_steps(DWORD at) {
    if (at == 1) {
        submit(0, 0, 4 * 1000, 0, 0, 0, 0, 0, 1);
        submit(1, 0, 4 * 1000, 0, 0, 0, 0, 0, 1);
        start(0);
        start(1);
    }
}
static void others_seen(char kind, DWORD voice, DWORD value) {
    (void)value;
    if (kind == 'P') {
        look(1 - voice);
    }
    if (kind == 'Q') {
        look(voice);
    }
    if (kind == 'F') {
        look(0);
    }
}
/* 知らせの中では受けない操作。 */
static void refused_steps(DWORD at) {
    if (at == 1) {
        Object *made = (Object *)0x55555555;
        result(make_with(1, 2, 48000, 16, 0, NULL));
        result(CALL(engine, 6, F7)(engine, (DWORD)&made, 2, 48000, 0, 0, 0, 0));
        result(CALL(engine, 7, F7)(engine, (DWORD)&made, 2, 48000, 0, 0, 0, 6));
        result(made == (Object *)0x55555555);
        result(CALL(engine, 8, F0)(engine));
        CALL(engine, 9, F0)(engine);
        CALL(voices[0], 18, F0)(voices[0]);
        look(0);
        result(CALL(voices[0], 1, F1)(voices[0], 0));
        result(CALL(voices[0], 2, F1)(voices[0], 0));
        result(CALL(engine, 3, F1)(engine, (DWORD)&engine_callback));
        CALL(engine, 4, F1)(engine, (DWORD)&engine_callback);
        result(CALL(engine, 1, F0)(engine));
        result(CALL(engine, 2, F0)(engine));
        result(CALL(voices[0], 28, F1)(voices[0], 22050));
        result(CALL(voices[0], 12, F2)(voices[0], 0x3F000000, 0));
    }
}

static DWORD halted_thread;
static void halted_seen(char kind, DWORD voice, DWORD value) {
    (void)voice;
    (void)value;
    if (kind == 'e') {
        halted_thread = GetCurrentThreadId();
    }
}
static void halted(void) {
    DWORD i;
    make(0, 2, 48000, 16);
    submit(0, 0, 4 * 5000, 0, 0, 0, 0, 0, 1);
    start(0);
    Sleep(50);
    CALL(engine, 9, F0)(engine);
    event_count = 0;
    act = NULL;
    on_event = halted_seen;
    left = 1000;
    halted_thread = 0;
    submit(0, 0, 400, 0, 0, 0, 0, 0, 2);
    flush(0);
    note('t', 1, 0, 0);
    stop(0, 0);
    flush(0);
    note('t', 2, 0, 0);
    submit(0, 0, 400, 0, 0, 0, 0, 0, 3);
    start(0);
    note('t', 3, 0, 0);
    Sleep(50);
    note('t', 4, 0, 0);
    line("halted.thread.same", halted_thread == GetCurrentThreadId());
    left = 3;
    CALL(engine, 8, F0)(engine);
    for (i = 0; i < 100 && left != 0; i++) {
        Sleep(10);
    }
    for (i = 0; i < event_count; i++) {
        char mark[3];
        mark[0] = events[i].kind;
        mark[1] = events[i].kind == 'E' || events[i].kind == 'F' ? 0 : (char)('0' + events[i].voice);
        mark[2] = 0;
        put(mark);
        if (events[i].kind == 'e' || events[i].kind == 'b') {
            put(":");
            put_plain(events[i].value);
            put("(");
            put_plain(events[i].queued);
            put(")");
        }
        put(" ");
    }
    put("\r\n");
    CALL(voices[0], 18, F0)(voices[0]);
    voices[0] = NULL;
}

/* 主の声を壊した後も拍が続くか。 */
static void orphan(void) {
    DWORD i;
    CALL(master, 18, F0)(master);
    master = NULL;
    Sleep(50);
    event_count = 0;
    act = NULL;
    on_event = NULL;
    left = 3;
    for (i = 0; i < 20 && left != 0; i++) {
        Sleep(10);
    }
    line("orphan.passes", event_count);
    left = 0;
}

static void quantum(void) {
    static const DWORD outs[] = {48000, 44100, 24000};
    static const DWORD rates[] = {1000, 8000, 11025, 22050, 32000, 44100, 48000, 96000};
    DWORD i, k;
    engine = NULL;
    line("quantum.create", (DWORD)XAudio2Create((void **)&engine, 0x8000, 1));
    CALL(engine, 3, F1)(engine, (DWORD)&engine_callback);
    for (i = 0; i < 3; i++) {
        DETAILS details;
        remake_master(2, outs[i]);
        CALL(master, 0, F1)(master, (DWORD)&details);
        value("quantum out", outs[i]);
        line(" now", details.rate);
        make(0, 2, 44100, 16);
        run("quantum", plain_steps, NULL, 5);
        make(0, 2, 48000, 32);
        run("quantum.float", plain_steps, NULL, 5);
    }
    for (k = 0; k < sizeof rates / sizeof rates[0]; k++) {
        Object *mix = NULL;
        DETAILS details;
        value("quantum submix", rates[k]);
        value(" got", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&mix, 2, rates[k], 0, 0, 0, 0));
        if (mix != NULL) {
            CALL(mix, 0, F1)(mix, (DWORD)&details);
            value(" now", details.rate);
            CALL(mix, 18, F0)(mix);
        }
        put("\r\n");
    }
    CALL(master, 18, F0)(master);
    line("quantum.release", (DWORD)CALL(engine, 2, F0)(engine));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudioend: start\r\n");
    CoInitialize(NULL);
    XAudio2Create((void **)&engine, 0, 1);
    remake_master(2, 48000);
    CALL(engine, 3, F1)(engine, (DWORD)&engine_callback);
    make(0, 2, 48000, 16);
    run("refill", refill_steps, refill_seen, 11);
    make(0, 2, 48000, 16);
    run("inside", inside_steps, inside_seen, 13);
    make(0, 2, 48000, 16);
    run("marks", marks_steps, marks_seen, 11);
    make(0, 2, 11025, 16);
    run("hold", hold_steps, NULL, 18);
    make(0, 2, 48000, 16);
    make(1, 2, 48000, 16);
    run("others", others_steps, others_seen, 5);
    make(0, 2, 48000, 16);
    run("refused", refused_steps, NULL, 3);
    halted();
    orphan();
    CALL(engine, 4, F1)(engine, (DWORD)&engine_callback);
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    quantum();
    put("xaudioend: end\r\n");
    ExitProcess(42);
}
