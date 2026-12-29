#define UNICODE
#include <windows.h>
#include <shellapi.h>
static UINT tb; static void add(HWND h){NOTIFYICONDATAW n={0};n.cbSize=sizeof n;n.hWnd=h;n.uID=4;n.uFlags=7;n.uCallbackMessage=WM_APP+1;n.hIcon=LoadIconW(0,(LPCWSTR)IDI_INFORMATION);lstrcpyW(n.szTip,L"Fake Discord");Shell_NotifyIconW(NIM_ADD,&n);}
LRESULT CALLBACK P(HWND h,UINT m,WPARAM w,LPARAM l){
 if(m==tb)add(h);
 if(m==WM_APP+1&&l==WM_RBUTTONUP){HMENU p=CreatePopupMenu();AppendMenuW(p,0,1,L"Open");AppendMenuW(p,0,2,L"Quit Fake Discord");POINT q;GetCursorPos(&q);SetForegroundWindow(h);
  int r=TrackPopupMenu(p,TPM_RETURNCMD|TPM_BOTTOMALIGN|TPM_RIGHTALIGN,q.x,q.y,0,h,0);if(r==2)DestroyWindow(h);return 0;}
 if(m==WM_DESTROY)PostQuitMessage(0); return DefWindowProcW(h,m,w,l);}
int WINAPI WinMain(HINSTANCE i,HINSTANCE a,LPSTR b,int c){tb=RegisterWindowMessageW(L"TaskbarCreated");WNDCLASSW k={0};k.lpfnWndProc=P;k.hInstance=i;k.lpszClassName=L"faketray";RegisterClassW(&k);
 HWND h=CreateWindowW(L"faketray",L"",WS_POPUP,0,0,0,0,0,0,i,0);add(h);MSG m;while(GetMessageW(&m,0,0,0)>0){TranslateMessage(&m);DispatchMessageW(&m);}return 0;}
