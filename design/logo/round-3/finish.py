from create import *
from PIL import Image,ImageDraw
sheet=Image.new('RGB',(1250,540),'#f1f2f4');draw=ImageDraw.Draw(sheet)
for i,(slug,name,d) in enumerate(paths):
 im=Image.open(p/'sketches'/f'{slug}.256.png');x=(i%5)*250;y=(i//5)*270;sheet.paste(im,(x,y),im);draw.text((x+20,y+245),f'{i+1:02} {name}',fill='black')
sheet.save(p/'sketch-contact-sheet.png')
reasons={
'jet':'Reject: too close to Surge; the rising elbow remains generic.',
'confluence':'Select: two continuous streams converge into a long, round-ended horizontal dash. The broad junction gives the mark a filled, compact silhouette without an enclosed letter or face.',
'slipstream':'Select: the substantial lower stream bends smoothly into the horizontal dash at the right. A tapered upper wake adds speed and variable weight while keeping the silhouette open.',
'crest':'Reject: pointed rising tail suggests an animal profile.',
'delta':'Reject: forked inlet feels like an arrow or diagram.',
'orbit':'Reject: reads as G; wrong letter.',
'ribbon':'Reject: square tip weakens the literal dash; too close to Fold.',
'wake':'Select: a generous capsule is the literal dash, suspended above a tapered flowing current. Their shared horizontal momentum makes a calm, legible symbol with a distinctive two-part silhouette.',
'drift':'Reject: close to Surge and Jet; shallow lower bend has little identity.',
'current':'Reject: stacked strokes suggest a menu or generic speed lines.'}
(p/'critique.md').write_text('# Sketch decisions\n\n'+'\n\n'.join(f'{n}: {reasons[s]}' for s,n,d in paths))
cards=[]
for slug,name,d in paths:
 if slug not in ['confluence','slipstream','wake']:continue
 icon=svg(d,True,'url(#m)')
 # Color is carried by the surface; the silhouette stays identical in monochrome.
 colors={'confluence':('#254d58','#091e29'),'slipstream':('#433665','#161125'),'wake':('#80502d','#291b15')}
 a,b=colors[slug];icon=icon.replace('#283b57',a).replace('#0b1323',b)
 glyph=svg(d).replace('width="1024" height="1024"','width="16" height="16"')
 (p/f'{slug}-icon.svg').write_text(icon);(p/f'{slug}-glyph.svg').write_text(glyph)
 reason=reasons[slug].replace('Select: ','')
 (p/f'{slug}-rationale.md').write_text(reason)
 def uri(s):return 'data:image/svg+xml;base64,'+base64.b64encode(s.encode()).decode()
 cards.append(f'<article><h2>{name}</h2><img width="300" src="{uri(icon)}"><div class="sizes">'+''.join(f'<img width="{z}" height="{z}" src="{uri(icon)}">' for z in [256,64,16])+f'</div><div class="glyph"><span><img width="16" src="{uri(glyph)}"></span><span class="dark"><img width="16" src="{uri(glyph.replace(chr(34)+"black"+chr(34),chr(34)+"white"+chr(34)))}"></span></div><p>{reason}</p></article>')
contact='data:image/png;base64,'+base64.b64encode((p/'sketch-contact-sheet.png').read_bytes()).decode()
(p/'index.html').write_text('''<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>Dashflow - Round 3</title><style>body{background:#ededf1;color:#20232a;font:16px/1.6 system-ui;margin:40px}main{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:24px}article{padding:24px;background:white;border-radius:24px}article>img{max-width:100%}.sizes{display:flex;gap:16px;align-items:center;flex-wrap:wrap}.glyph{display:flex;gap:10px;margin-top:24px}.glyph span{padding:16px;background:#eee;border-radius:8px}.glyph .dark{background:#222}p{max-width:44em}.contact{width:100%}@media(max-width:1000px){main{grid-template-columns:1fr}}</style><h1>Dashflow / 03</h1><p>Filled forms. A visible dash. Continuous movement.</p><main>'''+''.join(cards)+f'</main><h2>Ten initial silhouettes</h2><img class="contact" src="{contact}"><p>'+ '<br>'.join(f'{n}: {reasons[s]}' for s,n,d in paths)+'</p></html>')
(p/'README.md').write_text('Rebuild: uv run --with pillow python finish.py, then swift render.swift from this directory. Sketches: cd sketches && swift ../render.swift. Expected: transparent PNG exports at 1024, 256, 64, 16. Icon grid: 1024 canvas, 64 inset, 896 square surface, 202 corner radius; artwork inside central safe area. index.html embeds all assets. Review artifact: inspection.png shows every final export and enlarged 16px samples. This is original vector artwork; macOS material packaging remains an Icon Composer integration task.\n')
