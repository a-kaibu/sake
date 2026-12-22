/* guest/loaddx43.c を、dwrite.dll を先に読み込んで行うゲスト。 */
#define LOAD_NAME "loaddw"
#define LOAD_FIRST "dwrite.dll"
#define LOAD_FIRST_ENTRY "DWriteCreateFactory"
#define LOAD_SECOND "winmm.dll"
#include "loaddx43.c"
