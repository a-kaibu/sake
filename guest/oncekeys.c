/*
 * プロセスで最初の GetSystemMetrics の準備 (AdjustWindowRectEx などが共にし、最後のエラーを 0 にする) を、文字の種類とキーの
 * 関数が済ませないかの縦断シナリオ (user32)。
 *
 * どの関数も一度ずつ呼び、最後のエラーを 1234 にして AdjustWindowRectEx (準備がまだなら最後のエラーが 0 になる) を呼び、
 * 後の最後のエラーを書く。一つでも準備を済ませれば 1234 のまま残る。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;
typedef unsigned short WORD;
typedef unsigned short WCHAR;

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT WCHAR *WINAPI CharNextW(const WCHAR *current);
IMPORT WCHAR *WINAPI CharPrevW(const WCHAR *start, const WCHAR *current);
IMPORT char *WINAPI CharNextExA(WORD page, const char *current, DWORD flags);
IMPORT char *WINAPI CharPrevExA(WORD page, const char *start, const char *current, DWORD flags);
IMPORT DWORD WINAPI CharLowerBuffW(WCHAR *text, DWORD length);
IMPORT DWORD WINAPI CharUpperBuffW(WCHAR *text, DWORD length);
IMPORT BOOL WINAPI IsCharAlphaA(char c);
IMPORT BOOL WINAPI IsCharAlphaNumericA(char c);
IMPORT BOOL WINAPI IsCharUpperA(char c);
IMPORT BOOL WINAPI IsCharLowerA(char c);
IMPORT BOOL WINAPI IsCharAlphaW(WCHAR c);
IMPORT UINT WINAPI MapVirtualKeyA(UINT code, UINT type);
IMPORT UINT WINAPI MapVirtualKeyW(UINT code, UINT type);
IMPORT UINT WINAPI MapVirtualKeyExA(UINT code, UINT type, HANDLE layout);
IMPORT UINT WINAPI MapVirtualKeyExW(UINT code, UINT type, HANDLE layout);
IMPORT short WINAPI VkKeyScanA(char c);
IMPORT short WINAPI VkKeyScanW(WCHAR c);
IMPORT short WINAPI VkKeyScanExA(char c, HANDLE layout);
IMPORT short WINAPI VkKeyScanExW(WCHAR c, HANDLE layout);
IMPORT int WINAPI ToAscii(UINT vk, UINT scan, const BYTE *state, WORD *text, UINT flags);
IMPORT int WINAPI ToAsciiEx(UINT vk, UINT scan, const BYTE *state, WORD *text, UINT flags, HANDLE layout);
IMPORT int WINAPI ToUnicode(UINT vk, UINT scan, const BYTE *state, WCHAR *text, int len, UINT flags);
IMPORT int WINAPI ToUnicodeEx(UINT vk, UINT scan, const BYTE *state, WCHAR *text, int len, UINT flags, HANDLE layout);
IMPORT int WINAPI GetKeyNameTextA(LONG key, char *text, int size);
IMPORT int WINAPI GetKeyNameTextW(LONG key, WCHAR *text, int size);
IMPORT int WINAPI GetKeyboardLayoutList(int count, HANDLE *list);
IMPORT HANDLE WINAPI GetKeyboardLayout(DWORD thread);
IMPORT HANDLE WINAPI ActivateKeyboardLayout(HANDLE layout, UINT flags);

#define MARK 1234u

void entry(void) {
    static const char narrow[] = "ab";
    static BYTE keys[256];
    static HANDLE list[8];
    WCHAR wide[8] = {'a', 'B', 'c', 0, 0, 0, 0, 0};
    char text[8];
    WORD ascii = 0;
    DWORD sum = 0;
    RECT rect = {0, 0, 640, 480};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    sum += (DWORD)(CharNextW(wide) - wide);
    sum += (DWORD)(CharPrevW(wide, wide + 2) - wide);
    sum += (DWORD)(CharNextExA(1252, narrow, 0) - narrow);
    sum += (DWORD)(CharPrevExA(1252, narrow, narrow + 2, 0) - narrow);
    sum += CharLowerBuffW(wide, 3);
    sum += CharUpperBuffW(wide, 3);
    sum += (DWORD)IsCharAlphaA('a');
    sum += (DWORD)IsCharAlphaNumericA('1');
    sum += (DWORD)IsCharUpperA('A');
    sum += (DWORD)IsCharLowerA('a');
    sum += (DWORD)IsCharAlphaW('a');
    line("text", sum);
    sum = MapVirtualKeyA('A', 0);
    sum += MapVirtualKeyW('A', 0);
    sum += MapVirtualKeyExA('A', 0, NULL);
    sum += MapVirtualKeyExW('A', 0, NULL);
    sum += (DWORD)VkKeyScanA('a');
    sum += (DWORD)VkKeyScanW('a');
    sum += (DWORD)VkKeyScanExA('a', NULL);
    sum += (DWORD)VkKeyScanExW('a', NULL);
    line("keys", sum);
    sum = (DWORD)ToAscii('A', 0x1E, keys, &ascii, 0);
    sum += (DWORD)ToAsciiEx('A', 0x1E, keys, &ascii, 0, NULL);
    sum += (DWORD)ToUnicode('A', 0x1E, keys, wide, 8, 0);
    sum += (DWORD)ToUnicodeEx('A', 0x1E, keys, wide, 8, 0, NULL);
    sum += (DWORD)GetKeyNameTextA(0x001E0000, text, 8);
    sum += (DWORD)GetKeyNameTextW(0x001E0000, wide, 8);
    sum += (DWORD)(GetKeyboardLayoutList(8, list) != 0);
    sum += (DWORD)(GetKeyboardLayout(0) == list[0]);
    sum += (DWORD)(ActivateKeyboardLayout(list[0], 0) == list[0]);
    line("names", sum);
    line("before", GetLastError());
    SetLastError(MARK);
    line("adjustex", (DWORD)AdjustWindowRectEx(&rect, 0x00CA0000u, FALSE, 0x100u));
    line("error", GetLastError());
    ExitProcess(42);
}
