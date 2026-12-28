"""Windows integration check for the real SDK's two-way framed JSON. No device or network."""
import json, os, queue, struct, subprocess, sys, threading, time
from pathlib import Path
assert sys.platform == 'win32', 'Run this hardware-negative test on the Windows build.'
exe=Path(os.environ.get('CARGO_TARGET_DIR','target'))/'debug'/'lite-logo.exe'
p=subprocess.Popen([str(exe)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
inbox=queue.Queue()
def reader():
    while True:
        head=p.stdout.read(4)
        if not head:break
        size=struct.unpack('<I',head)[0]
        assert 0<size<4*1024*1024
        inbox.put(json.loads(p.stdout.read(size)))
threading.Thread(target=reader,daemon=True).start()
def send(msg):
    raw=json.dumps(msg).encode()
    p.stdin.write(struct.pack('<I',len(raw))+raw)
    p.stdin.flush()

counter=100000
samples=0
spectrum=dict(available=True,playing=False,bands=[0.0]*12,level=0.0,bass=0.0,kick=0.0,
              hats=0.0,beat=False,beat_count=7,cover=[])
def feed(m):
    global samples
    assert m['method']=='music.spectrum' and m['params'] is None
    samples+=1
    send({'id':m['id'],'result':spectrum})
def ask(method,params=None):
    global counter
    counter+=1
    send(dict(id=counter,method=method,params=params))
    deadline=time.monotonic()+4
    while time.monotonic()<deadline:
        m=inbox.get(timeout=4)
        if 'method' in m:
            feed(m)
            continue
        assert m['id']==counter and 'result' in m,m
        return m['result']
    raise TimeoutError(method)
try:
    r=ask("init",dict(api=2,info={},settings={}))
    assert r['api']==2 and r['tools'][0]['name']=='lite_logo_blink'
    opts=r['tools'][0]['parameters']['properties']['effect']['enum']
    assert {'лава лампа','музыка бас','музыка обложка','подсветка голоса'}<=set(opts)
    if not samples:feed(inbox.get(timeout=3))
    assert ask('command','включи свет') is None
    assert 'Нет доступа' in ask('command','Джарвис, Лава-лампа!')
    assert 'Нет доступа' in ask('tool',{'name':'lite_logo_blink','arguments':{'effect':'музыка бас'}})
    assert 'Нет доступа' in ask('panel.action',{'action':'check','step':'','value':''})['message']
    menu=ask('panel.action',{'action':'audio'})
    assert len(menu['prompt']['options'])==11
    assert ask('panel.action',{'action':'audio','step':'audio','value':'cancel'})['message']=='Отменено.'
    assert 'счётчик ударов 7' in ask('command','статус светомузыки')
    assert ask('configure',{'music_auto':False,'voice_react':True}) is None
    while not inbox.empty():feed(inbox.get())
    assert ask('event',{'type':'dialog.speaking_start'}) is None
    # Hold a host reply in flight. The plugin must still accept a stop without deadlock.
    held=inbox.get(timeout=3)
    assert 'уже выключено' in ask('command','погаси логотип')
    feed(held)
    assert ask('event',{'type':'dialog.speaking_end','interrupted':True}) is None
    assert ask('configure',{'music_auto':True}) is None
    q=inbox.get(timeout=3)
    send({'id':q['id'],'error':'mock failure'})
    time.sleep(.09)
    assert 'спектр' in ask('command','проверь спектр').lower()
    assert ask('shutdown') is None
    p.stdin.close()
    assert p.wait(timeout=6)==0
    print('RPC 2 OK: init, spectrum, settings, menu, tool, events, stop during pending call, failure, shutdown')
finally:
    if p.poll() is None:p.kill()
