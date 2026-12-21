#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
static FILE *f;
#define MSG "\x82\x6c\x82\x72\x20\x83\x53\x83\x56\x83\x62\x83\x4e"
static unsigned char lv[256];
/* record: h,wt,mode u16, count u16, W,H u16 then per char: code u16 + W*H*3 level bytes */
static void set(int h,int wt,int mode,const unsigned short*c,int n){
 int W=h+12,H=h+8,i,x,y;unsigned short hd[6]={(unsigned short)h,(unsigned short)wt,(unsigned short)mode,(unsigned short)n,(unsigned short)W,(unsigned short)H};
 HFONT ft=CreateFontA(h,0,0,0,wt,0,0,0,SHIFTJIS_CHARSET,0,0,0,FIXED_PITCH,MSG);HDC dc=CreateCompatibleDC(0);
 BITMAPINFO bi={{sizeof(BITMAPINFOHEADER),W,-H,1,24,0}};unsigned char*p;HBITMAP b=CreateDIBSection(dc,&bi,0,(void**)&p,0,0);int st=(W*3+3)&~3;unsigned char*o=malloc(W*H*3);
 SelectObject(dc,b);HGDIOBJ of=SelectObject(dc,ft);SetTextColor(dc,0xffffff);SetBkColor(dc,0);SetBkMode(dc,mode);fwrite(hd,2,6,f);
 for(i=0;i<n;i++){char s[2]={(char)(c[i]>>8),(char)c[i]};memset(p,0,st*H);if(c[i]>255)TextOutA(dc,5,4,s,2);else TextOutA(dc,5,4,s+1,1);GdiFlush();
  for(y=0;y<H;y++)for(x=0;x<W;x++){unsigned char*q=p+y*st+x*3;o[(y*W+x)*3]=q[2];o[(y*W+x)*3+1]=q[1];o[(y*W+x)*3+2]=q[0];}
  fwrite(&c[i],2,1,f);fwrite(o,1,W*H*3,f);}
 SelectObject(dc,of);DeleteDC(dc);DeleteObject(b);DeleteObject(ft);free(o);}
int main(void){static unsigned short all[12000],pick[200];int n=0,i,j,k,a=0;WCHAR w[4];f=fopen("out.bin","wb");
 for(i=0x81;i<=0xef;i++){if(i>0x9f&&i<0xe0)continue;for(j=0x40;j<=0xfc;j++){char s[2]={(char)i,(char)j};if(j==0x7f)continue;if(MultiByteToWideChar(932,MB_ERR_INVALID_CHARS,s,2,w,4)==1)all[n++]=(unsigned short)(i<<8|j);}}
 for(i=0;i<63;i++)all[n++]=(unsigned short)(0xa1+i);
 for(i=0x20;i<0x7f;i++)all[n++]=(unsigned short)i;
 printf("chars %d\n",n);
 {static const int hs[]={60,24};for(k=0;k<2;k++){set(hs[k],700,1,all,n);set(hs[k],400,1,all,n);}}
 srand(4666);
 for(k=23;k<=160;k++){int m=k<=100?70:24,t;for(t=400;t<=700;t+=300){if(t==400&&k>100&&k%8)continue;for(i=0;i<m;i++){a=(a*1103515245+12345)&0x7fffffff;pick[i]=all[(a>>8)%n];}pick[0]='|';pick[1]='_';pick[2]='g';set(k,t,1,pick,m);}}
 fclose(f);return 0;}
