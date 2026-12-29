import ctypes, time, subprocess, base64, io, sys, os
from ctypes import wintypes
from PIL import ImageGrab
u = ctypes.windll.user32
u.SetProcessDPIAware()
W, H = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
print('画面', W, H)
def shot(n):
    im = ImageGrab.grab().convert('RGB'); b = io.BytesIO(); im.save(b, 'JPEG', quality=85)
    t = base64.b64encode(b.getvalue()).decode()
    for i in range(0, len(t), 4000): print('IMG', n, t[i:i+4000])
    return im
def click(x, y, right=False, wait=1):
    u.SetCursorPos(int(x), int(y)); time.sleep(.3)
    d, e = (8, 16) if right else (2, 4)
    u.mouse_event(d, 0, 0, 0, 0); time.sleep(.06); u.mouse_event(e, 0, 0, 0, 0); time.sleep(wait)
def bar():
    h = u.FindWindowW('Shell_TrayWnd', None); return h, bool(u.IsWindowVisible(h))
print('はじめのタスクバー', bar())
f = subprocess.Popen(['faketray.exe']); time.sleep(1)
n = subprocess.Popen([r'target\release\nagisa.exe', '--updated']); time.sleep(6)
shot(0)
click(W/2-143, H-94, wait=2)
print('置き換え中のタスクバー', bar())
im = shot(1)
y = H-24
bg = im.getpixel((W-3, y))
xs = [x for x in range(W//2, W-3) if sum(abs(a-b) for a, b in zip(im.getpixel((x, y)), bg)) > 24]
x = max(xs)-19
print('^', x)
click(x, y, wait=.4); print('聞いている間', bar()); time.sleep(2.2); shot(2)
w = 300; rx = min(max(x-w/2, 10), W-w-10); top = H-58-(52+126)+64
u.SetCursorPos(int(rx+46), int(top+26)); time.sleep(.6); shot(3)
click(rx+46, top+26, right=True, wait=1.2); shot(5)
p = wintypes.POINT(); u.GetCursorPos(ctypes.byref(p))
click(p.x-40, p.y-14, wait=1.5)
print('アプリは終了したか', f.poll() is not None); shot(4)
subprocess.run([r'target\release\nagisa.exe', '--quit']); time.sleep(5)
print('終わったあとのタスクバー', bar(), 'なぎさ', n.poll())
real = u.FindWindowW('Shell_TrayWnd', None)
for how in ('クラッシュ', 'クラッシュ2'):
    n = subprocess.Popen([r'target\release\nagisa.exe', '--updated']); time.sleep(7)
    u.SetCursorPos(W//2, 100); im = ImageGrab.grab().convert('RGB')
    print(how, '前', bar())
    click(W/2-143, H-94, wait=1)
    click(x, y, wait=.5)
    ear = u.FindWindowW('Shell_TrayWnd', None)
    n.kill(); t = time.time()
    while time.time()-t < 20 and not (u.FindWindowW('Shell_TrayWnd', None) == real and u.IsWindowVisible(real)): time.sleep(.05)
    print(how, '聞いている最中だったか', ear != real, '戻るまで %.1f秒' % (time.time()-t), '本物のタスクバー', bar()[0] == real, bar()[1])
    time.sleep(3); u.keybd_event(13, 0, 0, 0); u.keybd_event(13, 0, 2, 0); time.sleep(1)
    subprocess.run(['taskkill', '/f', '/im', 'nagisa.exe'], capture_output=True); time.sleep(1)
    open(os.environ['LOCALAPPDATA']+r'\Nagisa\running', 'w').close(); os.remove(os.environ['LOCALAPPDATA']+r'\Nagisa\running')
print(open(os.environ['LOCALAPPDATA']+r'\Nagisa\log.txt', encoding='utf8').read())
