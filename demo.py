from pathlib import Path
import base64, os
root = Path(__file__).resolve().parent
data = Path(os.environ.get("PRISM_SOUND_DEMO",root/"pulse-frames.bin")).read_bytes()
assert len(data)==9*400*22
out = Path(os.environ.get("PRISM_OUT",root/"dist"))
out.mkdir(exist_ok=True,parents=True)
html=(root/"preview.html").read_text("utf8")
html=html.replace('Лайт 1 · Световые сцены','Лайт 1 · Звук и свет').replace('Лайт 1 &nbsp; / &nbsp; Логотип','Лайт 1 &nbsp; / &nbsp; Звук и свет').replace("YaJarvis &nbsp; 1.1.0","Логотип &nbsp; 1.2.0")
html=html.replace('Предпросмотр на компьютере. Колонка не подключается. Реальные оттенки зависят от рассеивателя и яркости.','Демо без звука · Тестовый ритм 120 уд/мин и имитация речи. Первые шесть режимов — музыка, последние три — голос. Изменения действуют только в этом окне.')
html=html.replace('<div id="presets">','<div id="meter" aria-hidden="true"></div><div id="presets">').replace('</style>',"""#meter{display:flex;align-items:flex-end;gap:4px;height:53px;margin:-8px 0 24px}#meter i{width:100%;height:100%;background:linear-gradient(to top,#9e718f,#f7d8ba);border-radius:3px;transform-origin:bottom;transition:transform 55ms linear}#meter i:nth-child(-n+3){background:linear-gradient(to top,#9f324d,#ff9668)}#meter i:nth-child(n+9){background:linear-gradient(to top,#306474,#52ede4)}#meter i:nth-child(n+4):nth-child(-n+8){background:linear-gradient(to top,#44317d,#a994fa)}article{padding:27px 0}#phrase{margin-top:7px}h1{font-size:clamp(28px,3.8vw,42px)}</style>""")
html=html[:html.index('const labels=')]+"""
const labels=['Волна','Бас','Эквалайзер','Орбита','Обложка','Магма','Голос · Волна','Голос · Пульс','Голос · Спектр'];
const swatches=['#ff2659,#5441dc,#0ec4a9','#432afa,#ed073d,#ff5e7a','#ff3846,#443cfd,#04f5b0','#ff7142,#621aba,#48c2ea','#fc3205,#7802aa,#0b5aca','#860518,#f02e12,#ffb937','#002aff,#00aaff,#0fffc8','#002aff,#0fffc8,#002aff','#005aff,#0fffc8,#035aff'];
const bars=Array.from({length:12},()=>$('#meter').appendChild(document.createElement('i')));
"""+html[html.index('let idx='):]
html=html.replace("'«Джарвис, '+labels[i].toLowerCase()+'»'","i<6?'«Джарвис, светомузыка '+labels[i].toLowerCase()+'»':'Настройки → Голос Джарвиса → Рисунок ответа'").replace("'СЦЕНА 0'+(i+1)+' / 09'","i<6?'МУЗЫКА   0'+(i+1)+' / 06':'ГОЛОС   0'+(i-5)+' / 03'")
html=html[:html.index(' const len=i===')]+"""
 const j=(i*400+Math.min(399,Math.floor(t*20)))*22;
 bars.forEach((b,k)=>b.style.transform='scaleY('+Math.max(.05,frames[j+9+k]/255)+')');
 return Array.from(frames.subarray(j,j+9))
"""+html[html.index('}\nconst css='):]
html=html.replace('t=(t+dt*v)%(idx===8?176:45)','t=(t+dt*v)%20')
html=html.replace('DATA_FRAMES',base64.b64encode(data).decode())
(out/"Lite-Logo-Sound.html").write_text(html,encoding="utf-8")
