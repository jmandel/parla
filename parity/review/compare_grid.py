"""Many whole-number and round settings on recordings of round length, where a window or a step is a whole number of samples."""
import sys,os
sys.argv,av=[sys.argv[0]],sys.argv
import compare_cli as cmp
from compare_cli import *
import numpy as np,wave
from scipy.signal import lfilter
D=T+'/grid'; os.makedirs(D,exist_ok=True); rng=np.random.default_rng(4)
for sr,dur in ((44100,1.0),(16000,1.0),(48000,.8),(22050,1.2),(50000,.64),(11025,1.0),(8000,1.0),(32000,.5)):
    n=int(round(sr*dur)); t=np.arange(n)/sr; e=np.diff(np.floor(np.cumsum(120+60*np.sin(5*t))/sr),prepend=0)+.02*rng.standard_normal(n)
    for F,B in ((600,80),(1500,100),(2600,150)): q=np.exp(-np.pi*B/sr); e=lfilter([1],[1,-2*q*np.cos(2*np.pi*F/sr),q*q],e)
    e=(e/np.abs(e).max()*.7*32767).astype('<i2'); w=wave.open(f'{D}/g{sr}.wav','wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(sr); w.writeframes(e.tobytes()); w.close()
def jobs(name,groups,big):
    r=random.Random(name); J=[]
    J+=[('intensity',(f,0,1)) for f in range(10,400,1)]+[('intensity',(f,s,0)) for f in (49,50,64,80,98,100,128,160) for s in (.001,.002,.005,.01,.016,.02)]
    J+=[pitch(m,floor=f,ceil=c,step=s) for m in METH for f in list(range(20,200,7))+[49,50,60,75,80,98,100,160] for c,s in ((600,0),)]
    J+=[pitch(m,floor=f,step=s) for m in METH for f in (50,60,75,100) for s in (.001,.002,.004,.005,.01,.016,.02,.025)]
    J+=[('formants',(s,5,c,w,50)) for s in (0,.001,.005,.01) for c in (4000,5000,5500,8000) for w in (.01,.02,.025,.03,.05)]
    J+=[('harmonicity',(cc,s,f,.1,p)) for cc,p in ((1,1),(0,4.5),(0,3),(1,2)) for f in (40,49,50,60,75,80,98,100,120,150,160) for s in (.005,.01)]
    J+=[('cpps',((f,s,m,50),(1,.02,.0005,60,330,.05,.001,0,'Straight','Least squares'))) for f in (40,50,60,75,80,100,120,150,200) for s in (.002,.005,.01) for m in (4000,5000,8000)]
    return J
cmp.jobs_for=jobs
if len(av)>1: j0=jobs; cmp.jobs_for=lambda *a:[x for x in j0(*a) if x[0]==av[1]]
if __name__=='__main__':
    F=sorted(glob.glob(D+'/*.wav')); tot={}
    with cf.ThreadPoolExecutor(6) as ex:
        for name,res,st in ex.map(lambda f:one(f,()),F):
            c=collections.Counter(r[0] for r in res); print(name,dict(c),flush=True)
            seen=set()
            for r in res:
                if (r[0],r[1]) not in seen: seen.add((r[0],r[1])); print('   ',[str(x)[:150] for x in r]) if len(seen)<14 else None
            for k,(n,b,w) in st.items(): t=tot.setdefault(k,[0,0,0.]); t[0]+=n;t[1]+=b;t[2]=max(t[2],w)
    for k,t in sorted(tot.items()): print(f'{k:30s} n={t[0]} bad={t[1]} worst={t[2]:.3g}')
