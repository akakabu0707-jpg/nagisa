exec(open('look/go.py',encoding='utf8').read().split("print('はじめの")[0])
n = subprocess.Popen([r'target\release\nagisa.exe', '--updated']); time.sleep(6)
click(W/2-143, H-94, wait=2)
def key(c, up=None):
    u.keybd_event(c, 0, 0, 0); time.sleep(.04); u.keybd_event(c, 0, 2, 0); time.sleep(.07)
click(415, 744, wait=3); shot(0)
U = ctypes.windll.user32
def typ(s):
    for _ in range(20): key(8)
    f = u.GetFocus
    for c in s:
        if ord(c) < 128: key(u.VkKeyScanW(ord(c)) & 255)
        else:
            class K(ctypes.Structure): _fields_=[('vk',ctypes.c_ushort),('sc',ctypes.c_ushort),('fl',ctypes.c_ulong),('t',ctypes.c_ulong),('x',ctypes.c_void_p)]
            class I(ctypes.Structure): _fields_=[('ty',ctypes.c_ulong),('k',K),('pad',ctypes.c_ulonglong)]
            for fl in (4, 6):
                i = I(1, K(0, ord(c), fl, 0, None), 0); u.SendInput(1, ctypes.byref(i), ctypes.sizeof(I))
            time.sleep(.07)
for i, q in enumerate(['notpead', 'てrみなl', 'contorl', 'nihongotesuto'], 1):
    typ(q); time.sleep(3.5 if i > 3 else 1.5); shot(i)
typ('notpead'); time.sleep(1); key(13); time.sleep(4); shot(5)
subprocess.run([r'target\release\nagisa.exe', '--quit']); time.sleep(4); print('終わったあとのタスクバー', bar(), n.poll())
