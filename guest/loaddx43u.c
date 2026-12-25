/* guest/loaddx43.c を、user32 と gdi32 を import した実行ファイルで行うゲスト (体験版 47d8 と同じ)。 */
#define LOAD_NAME "loaddx43u"
#define LOAD_FIRST "d3dx9_43.dll"
#define LOAD_FIRST_ENTRY "D3DXCreateEffect"
#define LOAD_SECOND "d3dx9_35.dll"
#define LOAD_WITH_USER
#include "loaddx43.c"
