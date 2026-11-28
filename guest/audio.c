/*
 * 音声の縦断シナリオ (C3): waveOut の形式の問い合わせ、開閉、バッファの準備と送り出し、
 * 一時停止と再開、再生位置 (バイト・サンプル、空になった後は進まない)、リセット、
 * 通知 (CALLBACK_EVENT・CALLBACK_WINDOW・CALLBACK_FUNCTION) の順序とエラー。
 *
 * 音は 8000 Hz、モノラル、16 ビット (一秒 16000 バイト)、一つのバッファは 800 バイト (50 ms)。
 * 出力には、実行のたびに変わる値 (ハンドル、時刻、待った回数) を含めない。
 */
#include "out.h"
#include "winmm.h"

#define BUFFERS 3
#define BYTES 800

static short samples[BUFFERS][BYTES / 2];
static WAVEHDR headers[BUFFERS];
static WAVEFORMATEX format;
static HANDLE idle;

/* 関数の通知の記録 (手続きの中では何も呼ばない)。 */
static volatile UINT calls[16];
static volatile DWORD call_threads[16];
static volatile DWORD call_count;
static volatile DWORD_PTR call_instance;

static void CALLBACK on_wave(HWAVEOUT wave, UINT msg, DWORD_PTR instance, DWORD_PTR param1, DWORD_PTR param2) {
    (void)wave;
    (void)param1;
    (void)param2;
    if (call_count < 16) {
        calls[call_count] = msg;
        call_threads[call_count] = GetCurrentThreadId();
        call_count++;
    }
    call_instance = instance;
}

static void pause(DWORD millis) {
    WaitForSingleObject(idle, millis);
}

static void prepare_all(HWAVEOUT wave) {
    int i;
    for (i = 0; i < BUFFERS; i++) {
        headers[i].data = (char *)samples[i];
        headers[i].buffer_length = BYTES;
        headers[i].flags = 0;
        headers[i].loops = 0;
        line("prepare", waveOutPrepareHeader(wave, &headers[i], sizeof(WAVEHDR)));
    }
}

static void unprepare_all(HWAVEOUT wave) {
    int i;
    for (i = 0; i < BUFFERS; i++) {
        line("unprepare", waveOutUnprepareHeader(wave, &headers[i], sizeof(WAVEHDR)));
    }
}

static void flags(const char *name) {
    int i;
    put(name);
    for (i = 0; i < BUFFERS; i++) {
        put(" ");
        put_hex(headers[i].flags);
    }
    put("\r\n");
}

/* `header` が返ってくるまで待つ (待った回数は書かない)。 */
static DWORD wait_done(HANDLE event, const WAVEHDR *header) {
    int tries;
    for (tries = 0; tries < 200; tries++) {
        if (header->flags & WHDR_DONE) {
            return 1;
        }
        if (event != NULL) {
            WaitForSingleObject(event, 50);
        } else {
            pause(10);
        }
    }
    return 0;
}

static void position(const char *name, HWAVEOUT wave, UINT type) {
    MMTIME time;
    MMRESULT result;
    time.type = type;
    time.value = 0x77777777u;
    time.extra = 0;
    result = waveOutGetPosition(wave, &time, sizeof time);
    put(name);
    put(" result=");
    put_hex(result);
    put(" type=");
    put_hex(time.type);
    put(" value=");
    put_hex(time.value);
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void by_event(void) {
    HWAVEOUT wave = NULL;
    HANDLE event = CreateEventA(NULL, FALSE, FALSE, NULL);
    int i;

    MMRESULT result = waveOutOpen(&wave, WAVE_MAPPER, &format, (DWORD_PTR)event, 0, CALLBACK_EVENT);
    line("open.event", result);
    if (result != 0) {
        CloseHandle(event);
        return;
    }
    line("open.event.signaled", WaitForSingleObject(event, 0));
    position("position.open", wave, TIME_BYTES);

    line("write.unprepared", waveOutWrite(wave, &headers[0], sizeof(WAVEHDR)));
    prepare_all(wave);
    flags("flags.prepared");

    /* 一時停止の間は送っても鳴らない。 */
    line("pause", waveOutPause(wave));
    for (i = 0; i < BUFFERS; i++) {
        line("write", waveOutWrite(wave, &headers[i], sizeof(WAVEHDR)));
    }
    flags("flags.queued");
    line("paused.wait", WaitForSingleObject(event, 200));
    flags("flags.paused");
    position("position.paused", wave, TIME_BYTES);
    line("unprepare.queued", waveOutUnprepareHeader(wave, &headers[0], sizeof(WAVEHDR)));
    line("close.queued", waveOutClose(wave));

    /* 再開すると順に返ってくる。全て返った後、位置は送ったバイト数で止まる。 */
    line("restart", waveOutRestart(wave));
    line("done.last", wait_done(event, &headers[BUFFERS - 1]));
    flags("flags.done");
    pause(300);
    position("position.bytes", wave, TIME_BYTES);
    position("position.samples", wave, TIME_SAMPLES);
    position("position.ms", wave, TIME_MS);
    pause(200);
    position("position.underrun", wave, TIME_BYTES);

    /* 空になった後にもう一つ送ると、位置はそこから進む。 */
    line("write.again", waveOutWrite(wave, &headers[0], sizeof(WAVEHDR)));
    line("done.again", wait_done(event, &headers[0]));
    pause(300);
    position("position.again", wave, TIME_BYTES);

    /* リセット: 待っているバッファは全て返り、位置は 0 に戻る。 */
    line("pause.again", waveOutPause(wave));
    line("write.reset.0", waveOutWrite(wave, &headers[0], sizeof(WAVEHDR)));
    line("write.reset.1", waveOutWrite(wave, &headers[1], sizeof(WAVEHDR)));
    line("reset", waveOutReset(wave));
    flags("flags.reset");
    position("position.reset", wave, TIME_BYTES);
    unprepare_all(wave);
    flags("flags.unprepared");
    line("close", waveOutClose(wave));
    line("close.signaled", WaitForSingleObject(event, 0));
    line("close.again", waveOutClose(wave));
    CloseHandle(event);
}

static void by_window(void) {
    WNDCLASSA wc;
    HWND window;
    HWAVEOUT wave = NULL;
    MSG msg;
    MMRESULT result;
    int i, seen;

    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeAudio";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeAudio", "audio", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);

    result = waveOutOpen(&wave, WAVE_MAPPER, &format, (DWORD_PTR)window, 0x55, CALLBACK_WINDOW);
    line("open.window", result);
    if (result != 0) {
        DestroyWindow(window);
        return;
    }
    prepare_all(wave);
    for (i = 0; i < 2; i++) {
        waveOutWrite(wave, &headers[i], sizeof(WAVEHDR));
    }
    /* 通知は順に届く: 開いた、二つ返った。 */
    for (seen = 0; seen < 3; seen++) {
        line("window.get", (DWORD)GetMessageA(&msg, NULL, 0, 0));
        line("window.msg", msg.message);
        line("window.own", msg.hwnd == window);
        line("window.wparam.wave", msg.wparam == (WPARAM)wave);
        if (msg.message == WOM_DONE) {
            line("window.lparam.header", msg.lparam == (LPARAM)&headers[seen - 1]);
        }
    }
    unprepare_all(wave);
    line("close.window", waveOutClose(wave));
    line("window.close.get", (DWORD)GetMessageA(&msg, NULL, 0, 0));
    line("window.close.msg", msg.message);
    DestroyWindow(window);
}

static void by_function(void) {
    HWAVEOUT wave = NULL;
    DWORD i, main = GetCurrentThreadId();

    MMRESULT result = waveOutOpen(&wave, WAVE_MAPPER, &format, (DWORD_PTR)on_wave, 0x66, CALLBACK_FUNCTION);
    line("open.function", result);
    if (result != 0) {
        return;
    }
    prepare_all(wave);
    waveOutWrite(wave, &headers[0], sizeof(WAVEHDR));
    line("function.done", wait_done(NULL, &headers[0]));
    pause(100);
    unprepare_all(wave);
    line("close.function", waveOutClose(wave));
    pause(100);
    line("function.calls", call_count);
    for (i = 0; i < call_count && i < 16; i++) {
        put("function.call msg=");
        put_hex(calls[i]);
        put(" main=");
        put_hex(call_threads[i] == main);
        put("\r\n");
    }
    line("function.instance", (DWORD)call_instance);
}

void entry(void) {
    HWAVEOUT wave = NULL;
    WAVEFORMATEX bad;
    int i, j;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("audio: start\r\n");
    idle = CreateEventA(NULL, FALSE, FALSE, NULL);
    for (i = 0; i < BUFFERS; i++) {
        for (j = 0; j < BYTES / 2; j++) {
            samples[i][j] = (short)((j % 40) * 400 - 8000);
        }
    }
    line("devices.any", waveOutGetNumDevs() > 0);

    format.format_tag = WAVE_FORMAT_PCM;
    format.channels = 1;
    format.samples_per_sec = 8000;
    format.avg_bytes_per_sec = 16000;
    format.block_align = 2;
    format.bits_per_sample = 16;
    format.size = 0;
    line("query", waveOutOpen(NULL, WAVE_MAPPER, &format, 0, 0, WAVE_FORMAT_QUERY));
    bad = format;
    bad.format_tag = 0x7777;
    line("query.bad_tag", waveOutOpen(NULL, WAVE_MAPPER, &bad, 0, 0, WAVE_FORMAT_QUERY));
    bad = format;
    bad.block_align = 3;
    line("query.bad_align", waveOutOpen(NULL, WAVE_MAPPER, &bad, 0, 0, WAVE_FORMAT_QUERY));
    line("query.wave", wave == NULL);
    line("open.null_handle", waveOutOpen(NULL, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL));

    by_event();
    by_window();
    by_function();

    put("audio: done\r\n");
    ExitProcess(42);
}
