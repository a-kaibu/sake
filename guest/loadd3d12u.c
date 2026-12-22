/* guest/loaddx43.c を、d3d12.dll を先に、d3dcompiler_47.dll を次に読み込んで行うゲスト。 */
#define LOAD_NAME "loadd3d12u"
#define LOAD_FIRST "d3d12.dll"
#define LOAD_FIRST_ENTRY "D3D12CreateDevice"
#define LOAD_SECOND "d3dcompiler_47.dll"
#define LOAD_WITH_USER
#include "loaddx43.c"
