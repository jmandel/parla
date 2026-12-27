"""spectrogram, LTAS, resampling, resynthesis through the example "review", against Praat. usage: compare_core.py AUDIODIR OUT.json [pattern]"""
import sys
sys.argv,av=[sys.argv[0]],sys.argv
from compare_cli import *
import numpy as np
DRV=T+'/target/release/examples/review'
def rdp(p): # Praat object, short text -> header floats, body
    s=open(p).read().split('\n\n',1)[1].split(); return np.array([float(x) for x in s])
def one(f):
    name=os.path.basename(f)[:-4]; r=random.Random('c'+name); w=tempfile.mkdtemp(dir=T+'/work'); res=[]; st={}
    big=os.path.getsize(f)>400000
    def add(q,o,p,tol,where):
        s=st.setdefault(q,[0,0,0.]); o=np.atleast_1d(np.asarray(o,float)); p=np.atleast_1d(np.asarray(p,float))
        if o.shape!=p.shape: s[0]+=1;s[1]+=1;res.append((q,where,'shape',o.shape,p.shape,''));return
        with np.errstate(all='ignore'): d=np.abs(o-p)
        d[(o==p)|(np.isnan(o)&np.isnan(p))]=0; d[np.isnan(d)]=np.inf
        s[0]+=d.size; b=d>tol; s[1]+=int(b.sum()); m=float(d.max()) if d.size else 0; s[2]=max(s[2],m)
        if b.any(): i=int(np.argmax(d)); res.append((q,where,f'{int(b.sum())} of {d.size}, worst at {i}',o[i],p[i],m/tol if tol else 'exact'))
    try:
        dur=json.loads(sh([PRAATRS,'intensity','--floor','2000','--format','json',f]).stdout)[0]['to']; sr=None
        J=[('spectrogram',x) for x in [(.005,5000,.002,20),(.05,3000,.01,10),(.0021,11025,.001,40),(.03,0,.003,5),(.011,60000,.0005 if not big else .01,33.3),(.1,1000,.05,1)]]
        J+=[('ltas',(b,)) for b in (100,1000,13.7,333.3)]
        J+=[('resample',x) for x in [(8000,50),(12345.6,50),(44100,50),(96000,20),(16000,1),(9000,7),(3000,50)]] if not big else []
        def dt(): 
            k=r.randint(1,5); return ','.join(f'{x*dur!r}:{y!r}' for x,y in sorted((r.random(),r.choice([.3,.5,.8,1,1.3,2,2.5])) for _ in range(k)))
        def pt(): return ','.join(f'{x*dur!r}:{y!r}' for x,y in sorted((r.random(),r.uniform(40,600)) for _ in range(r.randint(1,9))))
        M=[(.01,75,600,1,'',''),(.01,75,600,1.4,'',''),(.01,75,600,1,dt(),''),(.004,60,350,.7,dt(),''),(.01,75,600,1,'',pt()),(.01,100,500,1,dt(),pt()),(.02,40,300,2.5,'',''),(.01,75,600,1,f'{dur/2!r}:3',''),(.01,75,600,1,f'{dur/2!r}:0.1','')]
        J+=[('manip',m) for m in (M if not big else M[:3])]
        o=[f's = Read from file: "{f}"','d = Get total duration']
        for i,(k,d) in enumerate(J):
            o+=['selectObject: s']
            if k=='spectrogram': o+=[f'nocheck To Spectrogram: {d[0]}, {d[1]}, {d[2]}, {d[3]}, "Gaussian"','if numberOfSelected ("Spectrogram") = 1',f'Save as short text file: "{w}/p{i}"','Remove','endif']
            if k=='ltas': o+=[f'nocheck To Ltas: {d[0]}','if numberOfSelected ("Ltas") = 1',f'Save as short text file: "{w}/p{i}"','Remove','endif']
            if k=='resample': o+=[f'q = Resample: {d[0]}, {d[1]}',f'Save as short text file: "{w}/p{i}"','removeObject: q']
            if k=='manip':
                o+=[f'nocheck To Manipulation: {d[0]}, {d[1]}, {d[2]}','if numberOfSelected ("Manipulation") = 1','m = selected ("Manipulation")']
                if d[5]:
                    o+=['t = Create PitchTier: "t", 0, d']+['Add point: '+x.replace(':',', ') for x in d[5].split(',')]
                else: o+=['t = Extract pitch tier']
                o+=['selectObject: t',f'Multiply frequencies: 0, d, {d[3]}','selectObject: m, t','Replace pitch tier','removeObject: t']
                if d[4]: o+=['t = Create DurationTier: "t", 0, d']+['Add point: '+x.replace(':',', ') for x in d[4].split(',')]+['selectObject: m, t','Replace duration tier','removeObject: t']
                o+=['random_initializeWithSeedUnsafelyButPredictably (1)','selectObject: m','q = nocheck Get resynthesis (overlap-add)','if numberOfSelected ("Sound") = 1','q = selected ("Sound")',f'Save as short text file: "{w}/p{i}"','removeObject: q','endif','removeObject: m','endif']
        open(w+'/s.praat','w').write('\n'.join(o)+'\n')
        p=sh([PRAAT,'--FULL-TRUST','--run',w+'/s.praat'],1500)
        if p.returncode: return name,[('PRAAT FAILED',p.stderr[-500:],'','','','')],{}
        inp='\n'.join('\t'.join([k,f,f'{w}/o{i}']+[str(x) for x in d]) for i,(k,d) in enumerate(J))+'\n'
        q=subprocess.run([DRV,'jobs'],input=inp,capture_output=True,text=True,timeout=1200); L=q.stdout.splitlines()
        if len(L)!=len(J): res.append(('CRASH',q.stderr[-400:],'','','',''))
        for i,((k,d),l) in enumerate(zip(J,L)):
            wh=k+str(d); P=f'{w}/p{i}'; ex=os.path.exists(P)
            if l=='PANIC': res.append(('PANIC',wh,q.stderr[-300:],'','','')); continue
            if ex!=(l=='ok'): res.append(('refusal '+k,wh,'',l,'ok' if ex else 'refused','')); st.setdefault('refusal '+k,[0,0,0.])[1]+=1; continue
            if not ex: continue
            v=rdp(P); O=np.fromfile(f'{w}/o{i}')
            if k in('spectrogram','ltas'):
                h=[v[2],v[3],v[4]]+([v[7],v[8],v[9]] if k=='spectrogram' else []); z=v[10:]
                add(k+' axes',O[:len(h)],h,1e-9,wh)
                if len(O)-len(h)!=len(z): res.append((k,wh,'size','','','')); continue
                x=O[len(h):]
                if k=='spectrogram':
                    x=x.reshape(int(v[2]),int(v[7])).T.reshape(-1); assert not np.isnan(x).any(); m=max(z.max()*1e-10,1e-300); x=10*np.log10(np.maximum(x,m)); z=10*np.log10(np.maximum(z,m))
                else: m=z.max()-100; assert not np.isnan(x).any(); x=np.maximum(x,m); z=np.maximum(z,m)
                add(k+' dB',x,z,1e-6,wh)
            else:
                nx=int(v[2]); z=v[10:]; add(k+' axis',O[:2] if k!='resample' else O[:3],[v[2],v[1]] if k=='manip' else [v[2],v[3],v[4]],1e-9,wh)
                h=3 if k=='manip' else 4; x=O[h:]; full=max(1,np.abs(z).max()) if len(z) else 1
                add(k+' samples',x/full,z/full if len(z)==len(x) else z,1e-6,wh)
            os.remove(P); os.remove(f'{w}/o{i}')
        return name,res,st
    except Exception as e:
        import traceback; return name,res+[('HARNESS',traceback.format_exc()[-400:],'','','','')],st
    finally: shutil.rmtree(w)
if __name__=='__main__':
    pat=av[3] if len(av)>3 else '.'; tot={};allres={}
    F=[f for f in sorted(glob.glob(av[1]+'/*.wav')) if re.search(pat,os.path.basename(f))]
    with cf.ThreadPoolExecutor(int(os.environ.get('W','4'))) as ex:
        for name,res,st in ex.map(one,F):
            allres[name]=res; print(name,'bad',len(res),dict(collections.Counter(r[0] for r in res)),flush=True)
            for k,(n,b,w) in st.items():
                t=tot.setdefault(k,[0,0,0.,'']); t[0]+=n;t[1]+=b
                if w>t[2]: t[2]=w;t[3]=name
    for k,t in sorted(tot.items()): print(f'{k:30s} n={t[0]:9d} bad={t[1]:6d} worst={t[2]:.3g} {t[3]}')
    print('files',len(F),'values',sum(t[0] for t in tot.values()))
    json.dump(allres,open(av[2],'w'),default=str)
