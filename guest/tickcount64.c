/* Virtual-time regression only: the host starts just below the 32-bit cutoff. */

typedef unsigned int u32;
typedef unsigned long long u64;
#define I __declspec(dllimport)
#define API __stdcall
I u32 API GetTickCount(void);
I u64 API GetTickCount64(void);
I void API Sleep(u32);
I void API SetLastError(u32);
I u32 API GetLastError(void);
I void API ExitProcess(u32);
void entry(void)
{
    const u32 marker=0x43693;
    SetLastError(marker);
    const u64 before=GetTickCount64();
    if(GetLastError()!=marker) ExitProcess(21);
    const u32 old32=GetTickCount();
    if(GetLastError()!=marker) ExitProcess(22);
    if((before>>32)!=0 || ((u32)before)<0xfffff800u || (old32-(u32)before)>16u) ExitProcess(23);
    Sleep(1400);
    SetLastError(marker);
    const u64 after=GetTickCount64();
    if(GetLastError()!=marker) ExitProcess(24);
    const u32 new32=GetTickCount();
    if(GetLastError()!=marker) ExitProcess(25);
    if((after>>32)!=1u || new32>2000u || (new32-(u32)after)>16u) ExitProcess(26);
    if(after<=before || (after-before)<1384u) ExitProcess(27);
    ExitProcess(0);
}
