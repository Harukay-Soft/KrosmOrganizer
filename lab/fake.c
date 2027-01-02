#include <windows.h>
int main(int c,char**v){WNDCLASSA w={0};w.lpfnWndProc=DefWindowProcA;w.lpszClassName="f";w.hbrBackground=(HBRUSH)6;RegisterClassA(&w);
for(int i=1;i<c;i++)CreateWindowA("f",v[i],WS_OVERLAPPEDWINDOW|WS_VISIBLE,20,20+i*30,200,150,0,0,0,0);
MSG m;while(GetMessageA(&m,0,0,0)>0){TranslateMessage(&m);DispatchMessageA(&m);}}
