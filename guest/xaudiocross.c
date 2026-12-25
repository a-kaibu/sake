/*
 * XAudio2 (2.9) の、ある声の知らせの中で行った他の声への操作が、同じ拍に効くか次の拍に効くかを確かめるゲスト。声 1 は後で作るので声 0 より先に
 * 鳴る。行の読み方は guest/xaudiopass.h。
 */
#include "xaudiopass.h"

static void both_steps(DWORD at) {
    DWORD i;
    for (i = 0; at == 1 && i < 2; i++) {
        submit(i, 0, 4 * 5000, 0, 0, 0, 0, 0, 1);
        submit(i, 0, 4 * 5000, 0, 0, 0, 0, 0, 2);
        submit(i, 0, 4 * 5000, 0, 0, 0, 0, 0, 3);
        start(i);
    }
    if (at == 3) {
        flush(0);
        flush(1);
    }
}
static void first_steps(DWORD at) {
    if (at == 1) {
        submit(1, 0, 4 * 5000, 0, 0, 0, 0, 0, 1);
        start(1);
        submit(0, 0, 4 * 5000, 0, 0, 0, 0, 0, 1);
        submit(0, 0, 4 * 5000, 0, 0, 0, 0, 0, 2);
        start(0);
    }
}
static void waiting_steps(DWORD at) {
    if (at == 1) {
        submit(1, 0, 4 * 5000, 0, 0, 0, 0, 0, 1);
        start(1);
        submit(0, 0, 4 * 5000, 0, 0, 0, 0, 0, 1);
    }
}
static void hungry_steps(DWORD at) {
    if (at == 1) {
        submit(1, 0, 4 * 5000, 0, 0, 0, 0, 0, 1);
        start(1);
        start(0);
    }
}
static void loop_steps(DWORD at) {
    if (at == 1) {
        submit(1, 0, 4 * 5000, 0, 0, 0, 0, 0, 1);
        start(1);
        submit(0, 0, 4 * 600, 0, 0, 0, 0, 255, 1);
        start(0);
    }
}
static int now(char kind, DWORD voice) { return kind == 'P' && voice == 1 && step == 4; }
static void stop_seen(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { stop(0, 0); } }
static void start_seen(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { start(0); } }
static void flush_seen(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { flush(0); } }
static void both_seen(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { stop(0, 0); flush(0); } }
static void ratio_seen(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { ratio(0, 2); } }
static void submit_seen(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { submit(0, 0, 4 * 5000, 0, 0, 0, 0, 0, 7); } }
static void mark_seen(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { CALL(voices[0], 23, F0)(voices[0]); } }
static void exit_seen(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { CALL(voices[0], 24, F1)(voices[0], 0); } }
static void set_seen(char kind, DWORD voice, DWORD value) {
    (void)value;
    if (now(kind, voice)) {
        CALL(voices[0], 20, F2)(voices[0], 0, 5);
        CALL(engine, 10, F1)(engine, 5);
    }
}
static void ratio_set_seen(char kind, DWORD voice, DWORD value) {
    (void)value;
    if (now(kind, voice)) {
        CALL(voices[0], 26, F2)(voices[0], 0x40000000, 5);
        CALL(engine, 10, F1)(engine, 5);
    }
}
/* 知らせの中で溜めた変更と、作った直後の拍。 */
static void late_seen(char kind, DWORD voice, DWORD value) {
    (void)value;
    if (kind == 'F' && step == 4) {
        stop(0, 0);
        flush(1);
    }
    (void)voice;
}

/* 拍の途中と、拍の間に、他のスレッドから行う操作。 */
static void ratio_first(void) { ratio(0, 2); }
static void flush_first(void) { flush(0); look(0); }
static void stop_first(void) { stop(0, 0); look(0); }
static void mark_first(void) { CALL(voices[0], 23, F0)(voices[0]); }
static void exit_first(void) { CALL(voices[0], 24, F1)(voices[0], 0); }
static void submit_first(void) { submit(0, 0, 4 * 5000, 0, 0, 0, 0, 0, 7); look(0); }
static void filter_first(void) {
    float set[3];
    float got[3] = {0, 0, 0};
    *(DWORD *)(void *)&set[0] = 0;
    set[1] = 0.5f;
    set[2] = 1;
    note('r', 9, (DWORD)CALL(voices[0], 8, F2)(voices[0], (DWORD)set, 0) & 0xFFFF, 0);
    CALL(voices[0], 9, F1)(voices[0], (DWORD)got);
    note('r', 9, bits_of(got[1]) >> 16, 0);
}
/* 他のスレッドが足したバッファと、続けて頼んだ掃き出しの順。 */
static void submit_flush_first(void) { submit(0, 0, 4 * 5000, 0, 0, 0, 0, 0, 7); flush(0); submit(0, 0, 4 * 5000, 0, 0, 0, 0, 0, 8); look(0); }
static void look_ratio(void) {
    float now = 0;
    ratio(0, 2);
    CALL(voices[0], 27, F1)(voices[0], (DWORD)&now);
    note('r', 9, bits_of(now) >> 16, 0);
}
static void ratio_across(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { note('r', 9, across(ratio_first), 0); } }
static void flush_across(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { note('r', 9, across(flush_first), 0); } }
static void stop_across(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { note('r', 9, across(stop_first), 0); } }
static void mark_across(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { note('r', 9, across(mark_first), 0); } }
static void exit_across(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { note('r', 9, across(exit_first), 0); } }
static void submit_across(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { note('r', 9, across(submit_first), 0); } }
static void submit_flush_across(char kind, DWORD voice, DWORD value) { (void)value; if (now(kind, voice)) { note('r', 9, across(submit_flush_first), 0); } }
/* 他のスレッドの足したバッファが加わる前に、知らせの中で足す。 */
static void submit_twice(char kind, DWORD voice, DWORD value) {
    (void)value;
    if (now(kind, voice)) {
        note('r', 9, across(submit_first), 0);
        submit(0, 0, 4 * 600, 0, 0, 0, 0, 0, 9);
        look(0);
    }
}
static void exit_later(char kind, DWORD voice, DWORD value) { (void)value; (void)voice; if (kind == 'F' && step == 4) { asked = exit_first; } }
static void filter_seen(char kind, DWORD voice, DWORD value) {
    float got[3];
    (void)value;
    if (kind == 'P' && voice == 1 && step > 3) {
        CALL(voices[0], 9, F1)(voices[0], (DWORD)got);
        note('r', 9, bits_of(got[1]) >> 16, 0);
        if (step == 4) {
            note('r', 9, across(filter_first), 0);
        }
    }
    if (kind == 'Q' && voice == 0 && step > 3) {
        CALL(voices[0], 9, F1)(voices[0], (DWORD)got);
        note('r', 9, bits_of(got[1]) >> 16, 0);
    }
}
static void flush_later(char kind, DWORD voice, DWORD value) { (void)value; (void)voice; if (kind == 'F' && step == 4) { asked = flush_first; } }
static void stop_later(char kind, DWORD voice, DWORD value) { (void)value; (void)voice; if (kind == 'F' && step == 4) { asked = stop_first; } }
static void ratio_later(char kind, DWORD voice, DWORD value) { (void)value; (void)voice; if (kind == 'F' && step == 4) { asked = look_ratio; } }

static void two(const char *name, void (*steps)(DWORD), void (*seen)(char, DWORD, DWORD)) {
    make(0, 2, 48000, 16);
    make(1, 2, 48000, 16);
    run(name, steps, seen, 7);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudiocross: start\r\n");
    CoInitialize(NULL);
    XAudio2Create((void **)&engine, 0, 1);
    CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, 0, 6);
    CALL(engine, 3, F1)(engine, (DWORD)&engine_callback);
    two("both", both_steps, NULL);
    two("stop", first_steps, stop_seen);
    two("start", waiting_steps, start_seen);
    two("flush", first_steps, flush_seen);
    two("stop.flush", first_steps, both_seen);
    two("ratio", first_steps, ratio_seen);
    two("submit", hungry_steps, submit_seen);
    two("mark", first_steps, mark_seen);
    two("exit", loop_steps, exit_seen);
    two("ratio.deferred", first_steps, ratio_set_seen);
    two("deferred", first_steps, set_seen);
    two("late", first_steps, late_seen);
    two("across.ratio", first_steps, ratio_across);
    two("across.flush", first_steps, flush_across);
    two("across.stop", first_steps, stop_across);
    two("across.mark", first_steps, mark_across);
    two("later.flush", first_steps, flush_later);
    two("later.stop", first_steps, stop_later);
    two("later.ratio", first_steps, ratio_later);
    two("across.exit", loop_steps, exit_across);
    two("later.exit", loop_steps, exit_later);
    two("across.submit", hungry_steps, submit_across);
    two("across.submit.flush", hungry_steps, submit_flush_across);
    two("across.submit.twice", hungry_steps, submit_twice);
    make_with(0, 2, 48000, 16, 8, NULL);
    make(1, 2, 48000, 16);
    run("across.filter", first_steps, filter_seen, 7);
    {
        /* 記録の設定。製品の DLL は何も出さず、渡した構造体も最後のエラーも残す。 */
        DWORD wanted[6] = {0xFFFFFFFF, 0, 1, 1, 1, 1};
        DWORD i;
        SetLastError(77);
        CALL(engine, 12, F2)(engine, 0, 0);
        line("debug.null", GetLastError());
        CALL(engine, 12, F2)(engine, (DWORD)wanted, 0);
        line("debug.set", GetLastError());
        for (i = 0; i < 6; i++) {
            line("debug.word", wanted[i]);
        }
    }
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    put("xaudiocross: end\r\n");
    ExitProcess(42);
}
