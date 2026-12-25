/*
 * フォルダーを選ぶ画面の絵の縦断シナリオ (shell32 の ExtractIconA・SHGetFileInfoA、user32 の DrawIconEx・DestroyIcon)。体験版 c02c の
 * Inno Setup の子 trial.tmp は、SHGetFileInfoA の答えた imageres.dll の -3 のアイコンを ExtractIconA で取り、画面と互換のビットマップの
 * 32x32 に DrawIconEx (DI_NORMAL) で描いて DestroyIcon で壊す。続けてスタートメニューのプログラムのフォルダーのアイコンも同じに扱う。
 *
 * 取り出した絵の色は Windows の版で違うので、変わった画素が在るかだけを書く。CreateIcon の決まった絵は画素を書く。各呼び出しの前に
 * 最後のエラーを 1234 にする。
 */
#include "paint.h"
#include "out.h"

typedef struct {
    HANDLE icon;
    int index;
    DWORD attributes;
    char display[260];
    char type[80];
} FILEINFO;

IMPORT HANDLE WINAPI ExtractIconA(HANDLE instance, LPCSTR file, UINT index);
IMPORT BOOL WINAPI DrawIconEx(HDC dc, int x, int y, HANDLE icon, int cx, int cy, UINT step, HBRUSH brush, UINT flags);
IMPORT HANDLE WINAPI CreateIcon(HANDLE instance, int width, int height, BYTE planes, BYTE bits, const BYTE *and_bits, const BYTE *xor_bits);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT DWORD WINAPI SHGetFileInfoA(LPCSTR path, DWORD attributes, FILEINFO *info, UINT size, UINT flags);
IMPORT LONG WINAPI SHGetFolderPathW(HANDLE owner, int folder, HANDLE token, DWORD flags, unsigned short *path);

#define MARK 1234u
#define BACK 0x00F0F0F0u

static const char IMAGERES[] = "C:\\Windows\\system32\\imageres.dll";
static HDC memory;
static FILEINFO info;

static void note_part(const char *name, const char *part, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put(part);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

static void note(const char *name, DWORD value) {
    note_part(name, "", value);
}

static void clear(void) {
    RECT all;
    HBRUSH brush = CreateSolidBrush(BACK);
    all.left = all.top = 0;
    all.right = all.bottom = 40;
    FillRect(memory, &all, brush);
    DeleteObject(brush);
    SetLastError(MARK);
}

static DWORD changed(void) {
    int x;
    int y;
    for (y = 0; y < 40; y++) {
        for (x = 0; x < 40; x++) {
            if (GetPixel(memory, x, y) != BACK) {
                return 1;
            }
        }
    }
    return 0;
}

static HANDLE extract(const char *name, LPCSTR file, UINT index) {
    HANDLE got;
    SetLastError(MARK);
    got = ExtractIconA(GetModuleHandleA(NULL), file, index);
    note_part(name, ".handle", (DWORD)got > 1u ? 2u : (DWORD)got);
    return got;
}

static void pixels(const char *name) {
    int x;
    int y;
    put(name);
    put("\r\n");
    for (y = 0; y < 40; y++) {
        char row[41];
        for (x = 0; x < 40; x++) {
            COLORREF color = GetPixel(memory, x, y);
            row[x] = color == BACK ? '.' : color == 0 ? '#' : color == 0xFFFFFFu ? 'o' : color == 0x0F0F0Fu ? 'x' : '?';
        }
        row[40] = 0;
        put(row);
        put("\r\n");
    }
}

static void made(const char *name, HANDLE icon, int x, int y, int cx, int cy, UINT flags) {
    clear();
    note_part(name, ".draw", (DWORD)DrawIconEx(memory, x, y, icon, cx, cy, 0, NULL, flags));
    pixels(name);
}

static void where(const char *name, LPCSTR path, DWORD attributes, UINT flags) {
    int i;
    unsigned char *bytes = (unsigned char *)&info;
    for (i = 0; i < (int)sizeof(info); i++) {
        bytes[i] = 0xAA;
    }
    SetLastError(MARK);
    note(name, SHGetFileInfoA(path, attributes, &info, 0x160, flags));
    put(" handle=");
    put_hex((DWORD)info.icon);
    put(" index=");
    put_hex((DWORD)info.index);
    put(" attributes=");
    put_hex(info.attributes);
    put(" type=");
    put_hex((unsigned char)info.type[0]);
    put(" display=");
    put((unsigned char)info.display[0] == 0xAA ? "(kept)" : info.display);
    put("\r\n");
}

void entry(void) {
    static BYTE and_bits[128];
    static BYTE xor_bits[128];
    static unsigned short wide[300];
    static char programs[300];
    HDC screen;
    HANDLE first;
    HANDLE second;
    HANDLE icon;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("seldir: start\r\n");
    first = extract("folder", IMAGERES, (UINT)-3);
    second = extract("folder.again", IMAGERES, (UINT)-3);
    note("folder.same", first == second);
    screen = GetDC(NULL);
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateCompatibleBitmap(screen, 40, 40));
    ReleaseDC(NULL, screen);
    clear();
    note("folder.draw", (DWORD)DrawIconEx(memory, 0, 0, first, 32, 32, 0, NULL, 3));
    note("folder.changed", changed());
    SetLastError(MARK);
    note("folder.destroy", (DWORD)DestroyIcon(first));
    note("folder.destroy_again", (DWORD)DestroyIcon(first));
    clear();
    note("folder.draw_destroyed", (DWORD)DrawIconEx(memory, 0, 0, first, 32, 32, 0, NULL, 3));
    note("folder.changed", changed());
    SetLastError(MARK);
    note("folder.other_destroy", (DWORD)DestroyIcon(second));
    note("null.draw", (DWORD)DrawIconEx(memory, 0, 0, NULL, 32, 32, 0, NULL, 3));
    note("null.dc", (DWORD)DrawIconEx(NULL, 0, 0, second, 32, 32, 0, NULL, 3));
    extract("missing.index", IMAGERES, (UINT)-31999);
    extract("missing.file", "C:\\Windows\\system32\\sake-none.dll", (UINT)-3);
    extract("missing.path", "C:\\sake-none\\none.dll", (UINT)-3);
    extract("empty", "", 0);
    for (i = 0; i < 128; i++) {
        int y = i / 4;
        and_bits[i] = (BYTE)(y < 16 ? 0xF0 : (i % 4 == 0 ? 0x81 : 0x00));
        xor_bits[i] = (BYTE)(y % 8 < 4 ? 0xCC : (i % 4 == 3 ? 0x0F : 0x01));
    }
    SetLastError(MARK);
    icon = CreateIcon(GetModuleHandleA(NULL), 32, 32, 1, 1, and_bits, xor_bits);
    note("made", icon != NULL);
    made("made.normal", icon, 0, 0, 32, 32, 3);
    made("made.moved", icon, 3, 5, 32, 32, 3);
    made("made.past", icon, -4, 20, 32, 32, 3);
    made("made.zero", icon, 0, 0, 0, 0, 3);
    made("made.mask", icon, 0, 0, 32, 32, 1);
    made("made.image", icon, 0, 0, 32, 32, 2);
    note("made.destroy", (DWORD)DestroyIcon(icon));
    where("where.windows", "C:\\Windows", 0, 0x1000);
    where("where.system32", "C:\\Windows\\System32", 0, 0x1000);
    where("where.root", "C:\\", 0, 0x1000);
    where("where.program_files", "C:\\Program Files (x86)", 0, 0x1000);
    SHGetFolderPathW(NULL, 2, NULL, 0, wide);
    for (i = 0; wide[i] != 0; i++) {
        programs[i] = (char)wide[i];
    }
    where("where.programs", programs, 0, 0x1000);
    where("where.programs_directory", programs, 0x10, 0x1000);
    i--;
    while (i > 0 && programs[i] != '\\') {
        i--;
    }
    programs[i] = 0;
    where("where.start_menu", programs, 0, 0x1000);
    put("seldir: end\r\n");
    ExitProcess(42);
}
