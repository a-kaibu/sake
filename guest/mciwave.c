/*
 * MCI で WAVE を鳴らす文字列と番号の命令 (winmm の mciSendStringA/W・mciSendCommandA/W・mciGetDeviceIDA/W・mciGetErrorStringW) の
 * 縦断シナリオ。古い体験版は、効果音を "open x.wav type waveaudio alias se" で開いて "play se" で鳴らす。
 *
 * 書くもの: 命令ごとの答え・最後のエラー・答えの文字列、時の単位を替えた長さと位置、終わりまで待つ再生の後の位置、知らせのメッセージ。
 * 鳴っている途中の位置は、装置の都合で変わるので書かない。ファイルの完全な名前は、今のディレクトリの後だけを書く。
 */
#include "winmm.h"
#include "out.h"
#include "mciparams.h"

IMPORT DWORD WINAPI mciSendStringA(const char *command, char *answer, UINT size, HWND callback);
IMPORT DWORD WINAPI mciSendStringW(const WORD *command, WORD *answer, UINT size, HWND callback);
IMPORT DWORD WINAPI mciSendCommandA(UINT device, UINT msg, WORD_PTR flags, void *params);
IMPORT DWORD WINAPI mciSendCommandW(UINT device, UINT msg, WORD_PTR flags, void *params);
IMPORT UINT WINAPI mciGetDeviceIDA(const char *name);
IMPORT UINT WINAPI mciGetDeviceIDW(const WORD *name);
IMPORT BOOL WINAPI mciGetErrorStringW(DWORD error, WORD *text, UINT size);
IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE pattern);
IMPORT BOOL WINAPI DeleteFileA(const char *name);

#define MARK 1234u
#define FRAMES 2000
/* 途中で止める音の長さ (1 秒)。遅い機械でも、止める命令が終わりより先に届く。 */
/* 8000 Hz で 10 秒。止める命令の前に鳴り終わると知らせは SUCCESSFUL になるので、CI の機械が数秒止まっても鳴っている長さにする
 * (1 秒の音は、play の後 1.2 秒待って stop すると実機でも SUCCESSFUL)。 */
#define LONG_FRAMES 80000

static DWORD notices;

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void end(void) {
    put("\r\n");
}

static void widen(WORD *to, const char *from) {
    while ((*to++ = (BYTE)*from++) != 0) {
    }
}

static void send(const char *command, HWND window) {
    char text[64];
    int i;
    for (i = 0; i < 64; i++) {
        text[i] = 'Z';
    }
    put("[");
    put(command);
    put("]");
    SetLastError(MARK);
    answer(" result", mciSendStringA(command, text, 63, window));
    text[63] = 0;
    put(" answer=");
    put(text);
    end();
}

/* 完全な名前の、最後の区切りから後と、名前の始まりの三文字の形。 */
static void send_file(void) {
    char text[300];
    const char *tail = text;
    const char *next;
    SetLastError(MARK);
    answer("info.file", mciSendStringA("info se file", text, 300, NULL));
    for (next = text; *next != 0; next++) {
        if (*next == '\\') {
            tail = next;
        }
    }
    put(text[1] == ':' && text[2] == '\\' ? " rooted tail=" : " relative tail=");
    put(tail);
    end();
}

/* 完全な名前の初めの文字は、ファイルを置いた場所で変わるので書かない。 */
static void send_cut(UINT size) {
    char text[300];
    int i;
    for (i = 0; i < 300; i++) {
        text[i] = 'Z';
    }
    SetLastError(MARK);
    answer("info.cut", mciSendStringA("info se file", text, size, NULL));
    put(" rest=");
    for (i = 1; i < 6; i++) {
        put_hex((BYTE)text[i]);
        put(i < 5 ? "," : "");
    }
    end();
}

/* 答えの入れ物の大きさ size の命令。 */
static void send_short(const char *command, UINT size) {
    char text[300];
    int i;
    for (i = 0; i < 300; i++) {
        text[i] = 'Z';
    }
    put("short[");
    put(command);
    put("]");
    SetLastError(MARK);
    answer(" result", mciSendStringA(command, text, size, NULL));
    put(" bytes=");
    for (i = 0; i < 16; i++) {
        put_hex((BYTE)text[i]);
        put(i < 15 ? "," : "");
    }
    end();
}

static void send_wide(const char *command, UINT size) {
    WORD wide[128];
    WORD text[64];
    char piece[2];
    int i;
    for (i = 0; i < 64; i++) {
        text[i] = 'Z';
    }
    widen(wide, command);
    put("W[");
    put(command);
    put("]");
    SetLastError(MARK);
    answer(" result", mciSendStringW(wide, text, size, NULL));
    put(" answer=");
    piece[1] = 0;
    for (i = 0; i < 20 && text[i] != 0; i++) {
        piece[0] = (char)text[i];
        put(piece);
    }
    put(" ends=");
    for (i = 0; i < 20; i++) {
        put(text[i] == 0 ? "0" : ".");
    }
    end();
}

static void write_wave(const char *name, WORD channels, DWORD rate, WORD bits, DWORD frames) {
    static BYTE file[44 + LONG_FRAMES * 4];
    DWORD *words = (DWORD *)(void *)file;
    WORD *halves = (WORD *)(void *)file;
    WORD align = (WORD)(channels * bits / 8);
    DWORD bytes = frames * align;
    DWORD done;
    DWORD i;
    HANDLE handle;
    words[0] = 0x46464952;
    words[1] = 36 + bytes;
    words[2] = 0x45564157;
    words[3] = 0x20746D66;
    words[4] = 16;
    halves[10] = 1;
    halves[11] = channels;
    words[6] = rate;
    words[7] = rate * align;
    halves[16] = align;
    halves[17] = bits;
    words[9] = 0x61746164;
    words[10] = bytes;
    for (i = 0; i < bytes; i++) {
        file[44 + i] = bits == 8 ? 0x80 : 0;
    }
    handle = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(handle, file, 44 + bytes, &done, NULL);
    CloseHandle(handle);
}

IMPORT void WINAPI Sleep(DWORD ms);
IMPORT DWORD WINAPI GetTickCount(void);

/* 鳴り始めを待ってから次の命令を送る。"play ... notify" の直後 (待ちなし) に止めると、実機の知らせは ABORTED にも SUCCESSFUL にもなる
 * (Windows で 150 回ずつ測ると、待ちなしは 2〜5 割が SUCCESSFUL、1 ミリ秒以上待つと 150 回すべて ABORTED)。 */
static void started_playing(void) {
    Sleep(50);
}

static void statuses(void) {
    send("status se length", NULL);
    send("status se position", NULL);
    send("status se mode", NULL);
    send("status se ready", NULL);
    send("status se time format", NULL);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x3B9) {
        notices++;
        put(" notify=");
        put_hex((DWORD)wparam);
        put(" device=");
        put_hex((DWORD)lparam);
        end();
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}


static void pump(DWORD tries) {
    MSG msg;
    DWORD before = notices;
    for (; tries != 0 && notices == before; tries--) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

/* 構造体の形にした引数を渡す。 */
static DWORD WINAPI send_a(UINT device, UINT msg, WORD_PTR flags, void *params) {
    return mciSendCommandA(device, msg, flags, params);
}

static DWORD WINAPI send_w(UINT device, UINT msg, WORD_PTR flags, void *params) {
    return mciSendCommandW(device, msg, flags, params);
}

static void command(const char *name, UINT device, UINT msg, DWORD flags, WORD_PTR *params, DWORD count, int wide) {
    DWORD i;
    SetLastError(MARK);
    answer(name, mci_call(wide ? send_w : send_a, device, msg, flags, params));
    for (i = 0; i < count; i++) {
        put(i == 0 ? " params=" : ",");
        put_hex((DWORD)params[i]);
#ifdef _WIN64
        /* 番地の幅の欄の上の 32 ビット。 */
        if ((params[i] >> 32) != 0) {
            put(" high=");
            put_hex((DWORD)(params[i] >> 32));
        }
#endif
    }
    end();
}

static void status(const char *name, UINT device, DWORD item, DWORD flags) {
    WORD_PTR params[4] = {0, 0x55555555, 0, 0};
    params[2] = item;
    command(name, device, 0x814, flags, params, 4, 0);
}

void entry(void) {
    static const char *const formats[] = {"milliseconds", "samples", "bytes", "ms", "frames", "tmsf"};
    static const DWORD items[] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 0x4001, 0x4002, 0x4003, 0x4004, 0x4005, 0x4006, 0x4007, 0x4008};
    static const DWORD abilities[] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 0x4001, 0x4002};
    char line_text[96];
    WNDCLASSA wc = {0};
    WORD wide[300];
    WORD wide_name[16];
    HWND window;
    WORD_PTR params[8];
    UINT device;
    DWORD i;
    DWORD k;
    DWORD started;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mciwave: start\r\n");
    wc.proc = proc;
    wc.class_name = "mciwave";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "mciwave", "", 0, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    write_wave("mciwave1.wav", 1, 8000, 8, FRAMES);
    write_wave("mciwave2.wav", 2, 22050, 16, FRAMES);
    write_wave("mciwave3.wav", 1, 8000, 8, LONG_FRAMES);
    send("open mciwave1.wav type waveaudio alias se", NULL);
    send("open mciwave1.wav type waveaudio alias se", NULL);
    statuses();
    for (i = 0; i < 6; i++) {
        for (k = 0; k < 96; k++) {
            line_text[k] = 0;
        }
        for (k = 0; k < 19; k++) {
            line_text[k] = "set se time format "[k];
        }
        for (k = 0; formats[i][k] != 0; k++) {
            line_text[19 + k] = formats[i][k];
        }
        send(line_text, NULL);
        send("status se length", NULL);
    }
    send("set se time format milliseconds", NULL);
    send("seek se to 100", NULL);
    send("status se position", NULL);
    send("seek se to end", NULL);
    send("status se position", NULL);
    send("seek se to 1000", NULL);
    send("seek se to start", NULL);
    send("play se wait", NULL);
    statuses();
    send("play se from 50 to 100 wait", NULL);
    send("status se position", NULL);
    send("play se from 100 to 50 wait", NULL);
    send("play se from 0 to 1000 wait", NULL);
    send("play se from 0 notify", window);
    pump(200);
    send("open mciwave3.wav type waveaudio alias long", NULL);
    send("play long from 0 notify", window);
    started_playing();
    send("play long from 0 notify", window);
    pump(200);
    /* 終わりまで鳴らす知らせ。10 秒より長く待つ。 */
    pump(2000);
    send("play long from 0 notify", window);
    started_playing();
    send("stop long", NULL);
    pump(200);
    send("status long mode", NULL);
    send("play long from 0", NULL);
    send("pause long", NULL);
    send("status long mode", NULL);
    send("pause long", NULL);
    send("resume long", NULL);
    send("status long mode", NULL);
    send("stop long", NULL);
    send("resume long", NULL);
    send("stop long notify", window);
    pump(200);
    send("pause long", NULL);
    send("status long mode", NULL);
    send("play se from 0 notify", window);
    send("play se from 0 to 1000", NULL);
    pump(200);
    send("play long from 0 notify", window);
    started_playing();
    send("seek long to 10", NULL);
    pump(200);
    send("status long mode", NULL);
    send("status long position", NULL);
    send("close long", NULL);
    send("play se from 0 notify", window);
    send("seek se to 1000", NULL);
    pump(200);
    send("seek se to end", NULL);
    started = GetTickCount();
    send("play se wait", NULL);
    put("play.end.quick=");
    put_hex(GetTickCount() - started < 125);
    end();
    send("status se volume", NULL);
    send("setaudio se volume to 500", NULL);
    send("status se channels", NULL);
    send("status se bitspersample", NULL);
    send("status se samplespersec", NULL);
    send("status se number of tracks", NULL);
    send("status se media present", NULL);
    send("status se current track", NULL);
    send("status se length track 1", NULL);
    send("status se start position", NULL);
    send("status se bogus", NULL);
    send("capability se can play", NULL);
    send("capability se can record", NULL);
    send("capability se device type", NULL);
    send("capability se has audio", NULL);
    send("capability se has video", NULL);
    send("capability se uses files", NULL);
    send("capability se compound device", NULL);
    send("info se product", NULL);
    send_file();
    send("play se repeat", NULL);
    send("play", NULL);
    send("bogus se", NULL);
    send("", NULL);
    send("window se state show", NULL);
    send("SET SE TIME FORMAT MS", NULL);
    send_wide("status se length", 64);
    send_wide("status se length", 3);
    send_wide("status se length", 0);
    send_short("status se length", 4);
    send_short("status se length", 3);
    send_short("status se length", 0);
    send_short("status se length", 5);
    send_short("status se length", 6);
    send_short("status se length", 7);
    send_short("status se length", 8);
    send_short("info se product", 6);
    send_short("info se product", 7);
    send_short("info se product", 8);
    send_short("status none length", 0);
    send_short("status none length", 1);
    send_wide("status se length", 4);
    for (i = 1; i < 14; i++) {
        send_short("status se length", (UINT)i);
        send_wide("status se length", (UINT)i);
        send_short("status se mode", (UINT)i);
        send_wide("status se media present", (UINT)i);
        send_short("info se product", (UINT)i);
        send_wide("info se product", (UINT)i);
    }
    send_short("info se product", 0);
    send_wide("info se product", 0);
    send_short("status se mode", 0);
    send_short("capability se device type", 5);
    send_short("status se time format", 3);
    send_short("status se channels", 11);
    send_short("status se channels", 12);
    send_short("info se file", 0);
    send_short("info se file", 1);
    send_wide("info se file", 1);
    send_cut(4);
    send_short("open mciwave2.wav type waveaudio alias small", 8);
    send_short("status small mode", 4);
    send_short("close small", 0);
    send_short("seek se to 0", 0);
    send_wide("status none length", 64);
    send_wide("open mciwave2.wav type waveaudio alias second", 64);
    send_wide("status second length", 64);
    send("seek second to 50", NULL);
    send("status second position", NULL);
    send("set second time format samples", NULL);
    send("status second position", NULL);
    send("set second time format ms", NULL);
    send("seek second to 33", NULL);
    send("status second position", NULL);
    send("set second time format bytes", NULL);
    send("status second position", NULL);
    send("seek second to 7", NULL);
    send("status second position", NULL);
    send("set second time format ms", NULL);
    send("seek second to 91", NULL);
    send("status second position", NULL);
    send("play second from 0 notify", window);
    pump(200);
    widen(wide_name, "second");
    device = mciGetDeviceIDA("se");
    send("seek se to 34", NULL);
    SetLastError(MARK);
    answer("id.first", mciGetDeviceIDA("se"));
    end();
    SetLastError(MARK);
    answer("id.second", mciGetDeviceIDW(wide_name));
    end();
    SetLastError(MARK);
    answer("id.upper", mciGetDeviceIDA("SE"));
    end();
    SetLastError(MARK);
    answer("id.none", mciGetDeviceIDA("none"));
    end();
    SetLastError(MARK);
    answer("id.all", mciGetDeviceIDA("all"));
    end();
    for (i = 0; i < sizeof items / sizeof items[0]; i++) {
        status("status", device, items[i], 0x100);
    }
    status("status.track", device, 1, 0x110);
    status("status.start", device, 2, 0x300);
    status("status.noflag", device, 1, 0);
    for (i = 0; i < sizeof abilities / sizeof abilities[0]; i++) {
        params[0] = 0;
        params[1] = 0x55555555;
        params[2] = abilities[i];
        command("ability", device, 0x80B, 0x100, params, 3, 0);
    }
    command("pause.stopped", device, 0x809, 0, NULL, 0, 0);
    command("play.start", device, 0x806, 0, NULL, 0, 0);
    command("pause", device, 0x809, 0, NULL, 0, 0);
    status("status.paused", device, 4, 0x100);
    command("resume", device, 0x855, 0, NULL, 0, 0);
    status("status.playing", device, 4, 0x100);
    command("stop", device, 0x808, 2, NULL, 0, 0);
    command("seek.start", device, 0x807, 0x100, params, 0, 0);
    command("play.null", device, 0x806, 2, NULL, 0, 0);
    command("stop.null", device, 0x808, 0, NULL, 0, 0);
    params[0] = 0;
    params[1] = 0;
    params[2] = 100;
    command("play.range", device, 0x806, 0xE, params, 3, 0);
    status("status.position", device, 2, 0x100);
    params[1] = 50;
    command("seek", device, 0x807, 8, params, 2, 0);
    status("status.position", device, 2, 0x100);
    command("seek.start", device, 0x807, 0x100, params, 1, 0);
    command("seek.end", device, 0x807, 0x200, params, 1, 0);
    command("seek.none", device, 0x807, 0, params, 1, 0);
    params[1] = 9;
    params[2] = 0;
    command("set.samples", device, 0x80D, 0x400, params, 3, 0);
    status("status.length", device, 1, 0x100);
    params[1] = 77;
    command("set.bad", device, 0x80D, 0x400, params, 3, 0);
    command("set.none", device, 0x80D, 0, params, 3, 0);
    command("bogus", device, 0x9FF, 0, params, 0, 0);
    command("no.device", 99, 0x808, 0, params, 0, 0);
    params[0] = (WORD_PTR)window;
    command("play.notify", device, 0x806, 1, params, 0, 0);
    pump(200);
    command("close.short", device, 0x804, 0, NULL, 0, 0);
    command("close.closed", device, 0x804, 0, NULL, 0, 0);
    send("open mciwave3.wav type waveaudio alias long", NULL);
    device = mciGetDeviceIDA("long");
    params[0] = (WORD_PTR)window;
    params[1] = 0;
    params[2] = 0;
    command("play.closed", device, 0x806, 5, params, 0, 0);
    started_playing();
    command("close.wide", device, 0x804, 0, NULL, 0, 1);
    pump(200);
    params[0] = 0;
    params[1] = 0;
    params[2] = 522;
    params[3] = (WORD_PTR)"mciwave1.wav";
    params[4] = 0;
    command("open.typeid", 0, 0x803, 0x3200, params, 2, 0);
    command("close", (UINT)params[1], 0x804, 0, NULL, 0, 0);
    params[1] = 0;
    params[2] = (WORD_PTR)"waveaudio";
    command("open.typename", 0, 0x803, 0x2200, params, 2, 0);
    command("close", (UINT)params[1], 0x804, 0, NULL, 0, 0);
    params[1] = 0;
    command("open.byname", 0, 0x803, 0x200, params, 2, 0);
    command("close", (UINT)params[1], 0x804, 0, NULL, 0, 0);
    params[1] = 0;
    params[3] = (WORD_PTR)"missing.wav";
    command("open.missing", 0, 0x803, 0x2200, params, 2, 0);
    params[2] = (WORD_PTR)"nodevice";
    params[3] = (WORD_PTR)"mciwave1.wav";
    command("open.nodevice", 0, 0x803, 0x2200, params, 2, 0);
    send("open mciwave1.wav alias plain", NULL);
    send("play plain wait", NULL);
    send("close plain", NULL);
    send("open missing.wav type waveaudio alias gone", NULL);
    send("open mciwave1.wav type nodevice alias gone", NULL);
    send("open mciwave1.wav type waveaudio", NULL);
    send("open mciwave1.wav type waveaudio", NULL);
    send("open mciwave1.wav type waveaudio alias again", NULL);
    send("close again", NULL);
    send("status mciwave1.wav length", NULL);
    send("close mciwave1.wav", NULL);
    send("play mciwave1.wav wait", NULL);
    send("play mciwave1.wav from 50 to 100 wait", NULL);
    send("play mciwave1.wav from 0 to 1000 wait", NULL);
    send("play missing.wav wait", NULL);
    send("status mciwave1.wav length", NULL);
    send("capability mciwave1.wav can play", NULL);
    send("info mciwave1.wav product", NULL);
    send("close mciwave1.wav", NULL);
    send("play mciwave1.wav", NULL);
    send("status mciwave1.wav mode", NULL);
    Sleep(1000);
    send("open mciwave1.wav type waveaudio", NULL);
    send("close mciwave1.wav", NULL);
    send("play mciwave1.wav", NULL);
    if (mciGetDeviceIDA("mciwave1.wav") != 0) {
        send("stop mciwave1.wav", NULL);
    }
    Sleep(100);
    send("open mciwave1.wav type waveaudio", NULL);
    send("close mciwave1.wav", NULL);
    send("open \"mciwave1.wav\" type waveaudio alias \"two words\"", NULL);
    send("status \"two words\" length", NULL);
    send("close all", NULL);
    send("status second length", NULL);
    /* 0xE9 は 1252 の é。命令の文字列は既定のコードページから読まれる。 */
    write_wave("caf\xE9.wav", 1, 8000, 8, FRAMES);
    SetLastError(MARK);
    answer("open.accent", mciSendStringA("open caf\xE9.wav type waveaudio alias caf\xE9", NULL, 0, NULL));
    end();
    SetLastError(MARK);
    answer("play.accent", mciSendStringA("play caf\xE9 wait", NULL, 0, NULL));
    end();
    SetLastError(MARK);
    answer("close.accent", mciSendStringA("close caf\xE9", NULL, 0, NULL));
    end();
    DeleteFileA("caf\xE9.wav");
    send("open waveaudio alias empty", NULL);
    send("status empty length", NULL);
    send("close empty", NULL);
    for (i = 0; i < 300; i++) {
        wide[i] = 0xCCCC;
    }
    SetLastError(MARK);
    answer("wide.error", (DWORD)mciGetErrorStringW(0x107, wide, 300));
    for (i = 0; i < 300 && wide[i] != 0 && wide[i] != 0xCCCC; i++) {
    }
    put(" length=");
    put_hex(i);
    end();
    SetLastError(MARK);
    answer("wide.error.none", (DWORD)mciGetErrorStringW(1, wide, 300));
    end();
    wide[5] = 0xCCCC;
    SetLastError(MARK);
    answer("wide.error.short", (DWORD)mciGetErrorStringW(0x107, wide, 5));
    put(" last=");
    put_hex(wide[4]);
    put_hex(wide[5]);
    end();
    DestroyWindow(window);
    DeleteFileA("mciwave1.wav");
    DeleteFileA("mciwave2.wav");
    put("mciwave: end\r\n");
    ExitProcess(42);
}
