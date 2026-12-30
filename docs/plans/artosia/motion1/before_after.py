# the same presses in the build before and after, side by side, slowed four times
import json,subprocess,os,sys
from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
W='/home/claude/work/mo/'; F=ImageFont.truetype('/home/claude/artosia/crates/artosia-slides/assets/fonts/'+sorted(f for f in os.listdir('/home/claude/artosia/crates/artosia-slides/assets/fonts') if 'Archivo' in f)[0],34) if os.path.isdir('/home/claude/artosia/crates/artosia-slides/assets/fonts') else ImageFont.load_default(34)
OLD,NEW='/home/claude/work/artosia-m0','/home/claude/work/recbin/artosia'
def frames(exe,name,scene,events,start,n,extra=[]):
    d=Path(W+name); subprocess.run(['mkdir','-p',str(d)])
    json.dump({'events':events},open(W+name+'.json','w'))
    subprocess.run([exe,*extra,'--scene',scene,'--script',W+name+'.json','--frames',str(n),'--start',str(start),'--out',str(d),'--size','1366x768','--scale','1'],capture_output=True,check=True)
    return [Image.open(p).convert('RGB') for p in sorted(d.glob('frame_*.png'))][:n]
F=ImageFont.truetype('/home/claude/artosia/crates/artosia-slides/assets/warta/fonts/ArchivoSemiCondensed-800.ttf',30)
G=ImageFont.truetype('/home/claude/artosia/crates/artosia-slides/assets/warta/fonts/ArchivoSemiCondensed-500.ttf',22)
parts=[("Another page",'start',[{'t':0.5,'type':'move','key':'tab-calendar'},{'t':0.8,'type':'tap','key':'tab-calendar'}],0.80),
 ("A dialog",'tab-notices',[{'t':0.5,'type':'move','key':'notice-add'},{'t':0.8,'type':'tap','key':'notice-add'}],0.80)]
N=56; SLOW=4
def tile(im,w=940): return im.resize((w,round(w*im.height/im.width)),Image.LANCZOS)
out=Path(W+'ba'); subprocess.run(['mkdir','-p',str(out)]); n=0
def put(title,a,b,first):
    global n
    for i in range(len(a)):
        c=Image.new('RGB',(1920,640),(12,12,13)); d=ImageDraw.Draw(c)
        ms=round(i*1000/60)
        d.text((14,14),title,font=F,fill='white'); d.text((1906,20),f'{ms} ms after the press, played four times slower',font=G,fill=(170,170,175),anchor='ra')
        c.paste(tile(a[i]),(12,96)); c.paste(tile(b[i]),(968,96))
        d.text((12,64),'Before',font=G,fill=(170,170,175)); d.text((968,64),'Now',font=G,fill='white')
        c.save(out/f'{n:04d}.png'); n+=1
    for _ in range(9): c.save(out/f'{n:04d}.png'); n+=1
if __name__=='__main__':
    for k,(title,scene,ev,start) in enumerate(parts):
        a=frames(OLD,f'ba-a{k}',scene,ev,start+0.0834,N); b=frames(NEW,f'ba-b{k}',scene,ev,start+0.0834,N); put(title,a,b,k)
    sp=[{'t':0.5,'type':'key','name':' '}]
    for k,(title,steps) in enumerate([("The room: one verse to the next",0),("The room: one announcement to the next",4)]):
        ev=[{'t':0.4+0.8*i,'type':'key','name':' '} for i in range(steps+1)]; s=0.4+0.8*steps
        a=frames('/home/claude/work/told/debug/artosia-output',f'ba-c{k}','steps',ev,s,40,['--window','audience']); b=frames('/home/claude/artosia/target/debug/artosia-output',f'ba-d{k}','steps',ev,s,40,['--window','audience']); put(title,a,b,k)
    subprocess.run(['ffmpeg','-y','-loglevel','error','-framerate','15','-i',str(out/'%04d.png'),'-f','lavfi','-i','anullsrc=r=44100:cl=mono','-shortest','-c:v','libx264','-pix_fmt','yuv420p','-crf','20','-c:a','aac','/home/claude/work/show/motion-before-after.mp4'],check=True)
