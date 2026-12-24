/* 体験版の画面を見て、操作を入れる手 (sake-trials record が使う)。何を待ち、いつ操作するかは呼ぶ側が決める。
 *
 * 環境変数 SAKE_TRIAL_EXE があれば、その実行ファイルの manifest を標準出力へ UTF-8 で書いて終わる (無ければ 1 で終わる)。
 * 無ければ、標準入力の一行ごとの命令に答える。体験版は、環境変数 SAKE_TRIAL_DIR (終わりは \) の下の実行ファイルから起動した全ての処理。
 *   look          "<処理の数> <左> <上> <幅> <高さ>" の行と、一番大きい窓のクライアントの画素 (幅 x 高さ x 4 バイト、上の行から)。窓が無ければ幅 0
 *   over          一番大きい窓の上のダイアログの文 (UTF-8 の一行。無ければ空)
 *   move X Y      矢印を画面の (X, Y) へ動かす
 *   button FLAGS  マウスのボタン (MOUSEEVENTF)
 *   key VK SCAN FLAGS  キー (KEYEVENTF)
 *   resize W H    画面の大きさを変え、変わった後の "<幅> <高さ>"
 *   stop          体験版の処理を全て止める
 * 答えの無い命令は、終わると空の行を返す。数は符号の無い 32 ビット (負の位置は 2 の補数)。 */
#include "../win.h"

typedef unsigned short WCHAR;
typedef struct { LONG x, y; } POINT;
typedef struct { LONG left, top, right, bottom; } RECT;
typedef BOOL(WINAPI *WINDOW_VISITOR)(HANDLE window, LPVOID context);
typedef struct { DWORD type; union { struct { LONG dx, dy; DWORD data, flags, time; SIZE_T extra; } mouse; struct { unsigned short vk, scan; DWORD flags, time; SIZE_T extra; } key; } u; } INPUT_RECORD;
typedef struct { DWORD size; LONG width, height; unsigned short planes, bits; DWORD compression, image, xdpi, ydpi, used, important; } BITMAP_HEADER;
/* DEVMODEW (220 バイト): 大きさは 68、欄の印は 72、幅と高さは 172 バイト目。 */
typedef struct { char device[68]; unsigned short size, extra; DWORD fields; char middle[96]; DWORD width, height; char rest[40]; } DEVICE_MODE;
_Static_assert(sizeof(DEVICE_MODE) == 220 && __builtin_offsetof(DEVICE_MODE, width) == 172, "DEVMODEW");

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT LPVOID WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT DWORD WINAPI GetEnvironmentVariableW(const WCHAR *name, WCHAR *buffer, DWORD size);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT BOOL WINAPI TerminateProcess(HANDLE process, DWORD code);
IMPORT HANDLE WINAPI LoadLibraryExW(const WCHAR *path, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI FindResourceW(HANDLE module, const WCHAR *name, const WCHAR *type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE found);
IMPORT LPVOID WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE found);
IMPORT int WINAPI WideCharToMultiByte(unsigned page, DWORD flags, const WCHAR *wide, int count, char *bytes, int size, LPCSTR fallback, BOOL *used);
IMPORT DWORD WINAPI CharUpperBuffW(WCHAR *text, DWORD count);
IMPORT BOOL WINAPI EnumWindows(WINDOW_VISITOR visit, LPVOID context);
IMPORT BOOL WINAPI EnumChildWindows(HANDLE parent, WINDOW_VISITOR visit, LPVOID context);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HANDLE window, DWORD *process);
IMPORT BOOL WINAPI IsWindowVisible(HANDLE window);
IMPORT BOOL WINAPI IsIconic(HANDLE window);
IMPORT BOOL WINAPI GetClientRect(HANDLE window, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HANDLE window, POINT *point);
IMPORT int WINAPI GetClassNameA(HANDLE window, char *name, int size);
IMPORT int WINAPI GetWindowTextW(HANDLE window, WCHAR *text, int size);
IMPORT HANDLE WINAPI GetForegroundWindow(void);
IMPORT BOOL WINAPI SetForegroundWindow(HANDLE window);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT unsigned WINAPI SendInput(unsigned count, INPUT_RECORD *inputs, int size);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HANDLE WINAPI GetDC(HANDLE window);
IMPORT int WINAPI ReleaseDC(HANDLE window, HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAP_HEADER *header, unsigned usage, LPVOID *bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI BitBlt(HANDLE to, int x, int y, int width, int height, HANDLE from, int from_x, int from_y, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);
IMPORT BOOL WINAPI DeleteObject(HANDLE object);
IMPORT BOOL WINAPI DeleteDC(HANDLE dc);

/* guest の .def に無い関数 (sake が持たないもの) は、名前から引く。 */
static BOOL(WINAPI *enum_processes)(DWORD *ids, DWORD size, DWORD *used);
static BOOL(WINAPI *image_name)(HANDLE process, DWORD flags, WCHAR *name, DWORD *size);
static BOOL(WINAPI *print_window)(HANDLE window, HANDLE dc, unsigned flags);
static LONG(WINAPI *change_display)(DEVICE_MODE *mode, DWORD flags);

#define LISTED 4096
#define LONGEST 1024
#define LEAST_WIDTH 32
#define LEAST_HEIGHT 24

/* 体験版のフォルダ (大文字にしたもの)。 */
static WCHAR folder[LONGEST];
static DWORD folder_length;
static DWORD games[LISTED], game_count;
static HANDLE windows[LISTED];
static DWORD window_count;
static HANDLE largest;
static LONG largest_area;

static void put(const void *bytes, DWORD count) {
    const char *at = bytes;
    while (count != 0) {
        DWORD written = 0;
        if (!WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), at, count, &written, NULL) || written == 0) ExitProcess(3);
        at += written;
        count -= written;
    }
}

static void put_number(LONG value, char after) {
    char text[16];
    DWORD at = sizeof text;
    unsigned rest = value < 0 ? 0u - (unsigned)value : (unsigned)value;
    text[--at] = after;
    do {
        text[--at] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest != 0);
    if (value < 0) text[--at] = '-';
    put(text + at, sizeof text - at);
}

/* 体験版の処理を集める。 */
static void find_games(void) {
    static DWORD ids[LISTED];
    static WCHAR name[LONGEST];
    DWORD used = 0;
    game_count = 0;
    enum_processes(ids, sizeof ids, &used);
    for (DWORD at = 0; at < used / sizeof ids[0]; at++) {
        HANDLE process = OpenProcess(0x1000 /* PROCESS_QUERY_LIMITED_INFORMATION */, FALSE, ids[at]);
        if (process == NULL) continue;
        DWORD length = LONGEST;
        if (image_name(process, 0, name, &length) && length > folder_length) {
            CharUpperBuffW(name, folder_length);
            DWORD same = 0;
            while (same < folder_length && name[same] == folder[same]) same++;
            if (same == folder_length) games[game_count++] = ids[at];
        }
        CloseHandle(process);
    }
}

static BOOL WINAPI visit_window(HANDLE window, LPVOID context) {
    (void)context;
    DWORD owner = 0;
    RECT client;
    GetWindowThreadProcessId(window, &owner);
    BOOL ours = FALSE;
    for (DWORD at = 0; at < game_count; at++) ours |= games[at] == owner;
    if (!ours || !IsWindowVisible(window) || IsIconic(window) || !GetClientRect(window, &client)) return TRUE;
    if (client.right < LEAST_WIDTH || client.bottom < LEAST_HEIGHT || window_count == LISTED) return TRUE;
    windows[window_count++] = window;
    if (client.right * client.bottom > largest_area) {
        largest_area = client.right * client.bottom;
        largest = window;
    }
    return TRUE;
}

/* 体験版の見えている窓を集める。 */
static void find_windows(void) {
    find_games();
    window_count = 0;
    largest = NULL;
    largest_area = 0;
    EnumWindows(visit_window, NULL);
}

static void send_key(DWORD vk, DWORD scan, DWORD flags) {
    INPUT_RECORD input = {.type = 1};
    input.u.key.vk = (unsigned short)vk;
    input.u.key.scan = (unsigned short)scan;
    input.u.key.flags = flags;
    SendInput(1, &input, sizeof input);
}

static void look(void) {
    find_windows();
    put_number((LONG)game_count, ' ');
    if (largest == NULL) {
        put("0 0 0 0\n", 8);
        return;
    }
    HANDLE front = GetForegroundWindow();
    BOOL ours = FALSE;
    for (DWORD at = 0; at < window_count; at++) ours |= windows[at] == front;
    if (!ours) {
        /* 前面に出せるのは最後の入力を受けた処理だけなので、Alt を一度押す。 */
        send_key(0x12, 0x38, 0);
        send_key(0x12, 0x38, 2);
        SetForegroundWindow(largest);
    }
    RECT client = {0, 0, 0, 0};
    POINT corner = {0, 0};
    GetClientRect(largest, &client);
    ClientToScreen(largest, &corner);
    BITMAP_HEADER header = {.size = sizeof header, .width = client.right, .height = -client.bottom, .planes = 1, .bits = 32};
    HANDLE screen = GetDC(NULL), memory = CreateCompatibleDC(screen);
    LPVOID bits = NULL;
    HANDLE bitmap = CreateDIBSection(memory, &header, 0, &bits, NULL, 0);
    BOOL drawn = FALSE;
    if (bitmap != NULL) {
        HANDLE old = SelectObject(memory, bitmap);
        if (corner.x == 0 && corner.y == 0 && client.right == GetSystemMetrics(0) && client.bottom == GetSystemMetrics(1)) {
            /* 画面いっぱいの窓 (画面を一人で使うものもある) は、画面から写す (SRCCOPY と CAPTUREBLT)。 */
            drawn = BitBlt(memory, 0, 0, client.right, client.bottom, screen, 0, 0, 0x00CC0020 | 0x40000000);
        } else {
            /* sake の画面は窓の中身の全てなので、窓に描かせて (PW_CLIENTONLY と PW_RENDERFULLCONTENT) 写す。画面からでは、はみ出した所、
             * タスクバーの下、別の窓が重なった所が別の絵になる。 */
            drawn = print_window(largest, memory, 3);
        }
        GdiFlush();
        SelectObject(memory, old);
    }
    put_number(corner.x, ' ');
    put_number(corner.y, ' ');
    put_number(drawn ? client.right : 0, ' ');
    put_number(drawn ? client.bottom : 0, '\n');
    if (drawn) put(bits, (DWORD)client.right * (DWORD)client.bottom * 4);
    if (bitmap != NULL) DeleteObject(bitmap);
    DeleteDC(memory);
    ReleaseDC(NULL, screen);
}

static BOOL WINAPI visit_text(HANDLE window, LPVOID context) {
    (void)context;
    static WCHAR wide[512];
    static char bytes[2048];
    int count = WideCharToMultiByte(65001, 0, wide, GetWindowTextW(window, wide, 512), bytes, sizeof bytes, NULL, NULL);
    for (int at = 0; at < count; at++)
        if (bytes[at] == '\r' || bytes[at] == '\n') bytes[at] = ' ';
    if (count > 0) {
        put(bytes, (DWORD)count);
        put(" / ", 3);
    }
    return TRUE;
}

static void over(void) {
    find_windows();
    for (DWORD at = 0; at < window_count; at++) {
        char name[8] = {0};
        GetClassNameA(windows[at], name, sizeof name);
        BOOL dialog = name[0] == '#' && name[1] == '3' && name[2] == '2' && name[3] == '7' && name[4] == '7' && name[5] == '0' && name[6] == 0;
        if (windows[at] == largest || !dialog) continue;
        put("# ", 2);
        EnumChildWindows(windows[at], visit_text, NULL);
    }
    put("\n", 1);
}

static void resize(DWORD width, DWORD height) {
    static DEVICE_MODE mode;
    mode.size = sizeof mode;
    mode.fields = 0x80000 | 0x100000; /* DM_PELSWIDTH と DM_PELSHEIGHT */
    mode.width = width;
    mode.height = height;
    change_display(&mode, 0);
    put_number(GetSystemMetrics(0), ' ');
    put_number(GetSystemMetrics(1), '\n');
}

static void stop(void) {
    find_games();
    for (DWORD at = 0; at < game_count; at++) {
        HANDLE process = OpenProcess(1 /* PROCESS_TERMINATE */, FALSE, games[at]);
        if (process != NULL) {
            TerminateProcess(process, 1);
            CloseHandle(process);
        }
    }
}

/* 実行ファイル `path` の manifest を書く。 */
__declspec(noreturn) static void manifest(const WCHAR *path) {
    HANDLE module = LoadLibraryExW(path, NULL, 0x2 | 0x20 /* LOAD_LIBRARY_AS_DATAFILE と AS_IMAGE_RESOURCE */);
    for (SIZE_T number = 1; module != NULL && number <= 3; number++) {
        HANDLE found = FindResourceW(module, (const WCHAR *)number, (const WCHAR *)24 /* RT_MANIFEST */);
        if (found != NULL) {
            const unsigned char *bytes = LockResource(LoadResource(module, found));
            DWORD size = SizeofResource(module, found);
            if (size >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE) {
                static char text[1 << 20];
                int count = WideCharToMultiByte(65001, 0, (const WCHAR *)(bytes + 2), (int)(size / 2 - 1), text, sizeof text, NULL, NULL);
                put(text, (DWORD)count);
            } else {
                DWORD mark = size >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF ? 3 : 0;
                put(bytes + mark, size - mark);
            }
            ExitProcess(0);
        }
    }
    ExitProcess(1);
}

/* 命令の一行を読み、語の頭の文字と数を取る。入力が終われば偽。 */
static BOOL command(char *verb, DWORD numbers[3]) {
    DWORD count = 0, read = 0;
    char byte = 0;
    *verb = 0;
    numbers[0] = numbers[1] = numbers[2] = 0;
    while (ReadFile(GetStdHandle((DWORD)-10), &byte, 1, &read, NULL) && read == 1) {
        if (byte == '\n') return TRUE;
        if (*verb == 0) *verb = byte;
        if (byte == ' ') count++;
        if (byte >= '0' && byte <= '9' && count >= 1 && count <= 3) numbers[count - 1] = numbers[count - 1] * 10 + (DWORD)(byte - '0');
    }
    return FALSE;
}

void entry(void) {
    HANDLE user32 = GetModuleHandleA("user32.dll"), kernel32 = GetModuleHandleA("kernel32.dll");
    BOOL(WINAPI *aware)(void) = GetProcAddress(user32, "SetProcessDPIAware");
    static WCHAR path[LONGEST];
    char verb;
    DWORD numbers[3];
    enum_processes = GetProcAddress(kernel32, "K32EnumProcesses");
    image_name = GetProcAddress(kernel32, "QueryFullProcessImageNameW");
    print_window = GetProcAddress(user32, "PrintWindow");
    change_display = GetProcAddress(user32, "ChangeDisplaySettingsW");
    if (GetEnvironmentVariableW((const WCHAR *)L"SAKE_TRIAL_EXE", path, LONGEST) != 0) manifest(path);
    folder_length = GetEnvironmentVariableW((const WCHAR *)L"SAKE_TRIAL_DIR", folder, LONGEST);
    if (folder_length == 0 || folder_length >= LONGEST || !aware()) ExitProcess(2);
    CharUpperBuffW(folder, folder_length);
    while (command(&verb, numbers)) {
        INPUT_RECORD mouse = {.type = 0};
        switch (verb) {
        case 'l': look(); continue;
        case 'o': over(); continue;
        case 'r': resize(numbers[0], numbers[1]); continue;
        case 'm': SetCursorPos((int)numbers[0], (int)numbers[1]); break;
        case 'b':
            mouse.u.mouse.flags = numbers[0];
            SendInput(1, &mouse, sizeof mouse);
            break;
        case 'k': send_key(numbers[0], numbers[1], numbers[2]); break;
        case 's': stop(); break;
        default: ExitProcess(4);
        }
        put("\n", 1);
    }
    ExitProcess(0);
}
