"""Compare the praatrs CLI with Praat on audio files with many settings.
usage: compare_cli.py AUDIODIR OUT.json [pattern] [groups]"""
import subprocess, sys, os, json, glob, random, math, re, collections, concurrent.futures as cf, tempfile, shutil
T=os.environ['REVIEW']  # folder with target/release/{praatrs,examples/review}, empty work/
PRAAT=os.environ.get('PRAAT_CMD') or os.environ['PRAAT']; PRAATRS=os.environ.get('PRAATRS',T+'/target/release/praatrs')
nan=float('nan')
def sh(c,t=600): return subprocess.run(c,capture_output=True,text=True,timeout=t)
def nums(path):
    s=open(path,encoding='utf-8',errors='replace').read().split('\n\n',1)[1]
    return [nan if x=='--undefined--' else (x if x.startswith('"') else float(x)) for x in s.split('\n') if x!='']
# ---------- settings
METH=['filtered-ac','raw-ac','filtered-cc','raw-cc']
def pitch(m,step=0,floor=None,ceil=None,cand=15,acc=0,att=.03,sil=None,voi=None,oc=None,oj=.35,vu=.14):
    filt='filt' in m
    d=dict(m=m,step=step,floor=floor or (50 if filt else 75),ceil=ceil or (800 if filt else 600),cand=cand,acc=acc,att=att,
      sil=sil if sil is not None else (.09 if filt else .03),voi=voi if voi is not None else (.5 if filt else .45),oc=oc if oc is not None else (.055 if filt else .01),oj=oj,vu=vu)
    return ('pitch',d)
def praat_pitch(d):
    n={'filtered-ac':'filtered autocorrelation','raw-ac':'raw autocorrelation','filtered-cc':'filtered cross-correlation','raw-cc':'raw cross-correlation'}[d['m']]
    a=[d['step'],d['floor'],d['ceil'],d['cand'],'"yes"' if d['acc'] else '"no"']+([d['att']] if 'filt' in d['m'] else [])+[d['sil'],d['voi'],d['oc'],d['oj'],d['vu']]
    return f'To Pitch ({n}): '+', '.join(map(str,a))
def cli_pitch(d):
    a=['pitch','--method',d['m'],'--floor',d['floor'],'--ceiling',d['ceil'],'--max-candidates',d['cand'],'--very-accurate','true' if d['acc'] else 'false','--attenuation-at-top',d['att'],'--silence-threshold',d['sil'],'--voicing-threshold',d['voi'],'--octave-cost',d['oc'],'--octave-jump-cost',d['oj'],'--voiced-unvoiced-cost',d['vu']]
    if d['step']: a+=['--time-step',d['step']]
    return a
def jobs_for(name,groups,big):
    r=random.Random(name); J=[]
    if 'pitch' in groups:
        for m in METH: J.append(pitch(m))
        ex=[pitch('filtered-ac',acc=1),pitch('raw-ac',acc=1,floor=40,ceil=400),pitch('raw-cc',acc=1,cand=4),pitch('filtered-cc',floor=30,ceil=1200,cand=3),
            pitch('raw-ac',cand=2,floor=100,ceil=500,step=.0037),pitch('raw-cc',cand=2,floor=150,ceil=1500,step=.02),pitch('raw-ac',floor=20,ceil=200),pitch('raw-cc',floor=25,ceil=300,sil=0,voi=.2),
            pitch('raw-ac',floor=300,ceil=3000,sil=.2),pitch('filtered-ac',floor=120,ceil=300,att=.5,vu=1),pitch('raw-cc',floor=400,ceil=5000,oc=.2),pitch('filtered-cc',acc=1,floor=60,ceil=500,att=.001),
            pitch('raw-ac',floor=60,ceil=2500,cand=60,step=.01),pitch('filtered-ac',cand=2,floor=75,ceil=600,oj=0,vu=0,sil=0,voi=0),
            pitch('raw-cc',floor=75,ceil=600,oc=0,oj=1.5,vu=.5,step=.001),pitch('raw-ac',floor=75,ceil=20000)]
        J+= ex if not big else [ex[0],ex[4]]
    if 'formants' in groups:
        F=[(0,5,5500,.025,50),(0,3,3300,.025,50),(0,3.5,4000,.03,50),(.01,4,4500,.02,100),(0,4.5,5000,.04,50),(.004,6,6500,.025,50),(0,6.5,8000,.015,30),(0,7,7700,.01,50),(.01,5,30000,.025,50),(.01,5.5,60000,.025,50),(.05,5,5500,.15,50),(.003,3,5500,.006,50),(.01,5,0,.025,50),(.01,2,2500,.025,5000),(.01,5,5500,.025,1),(.01,1,1200,.05,50),(.01,.5,1000,.05,50),(.02,12,11000,.03,50),(.01,5,5123.4,.0251,47)]
        J+=[('formants',f) for f in (F if not big else F[:2])]
    if 'intensity' in groups:
        I=[(100,0,1),(50,0,1),(75,.01,0),(400,.0003 if not big else .005,1),(1000,0,0),(20,.05,1),(133.7,.0071,1)]
        J+=[('intensity',i) for i in I]
    if 'harmonicity' in groups:
        H=[(1,.01,75,.1,1),(0,.01,75,.1,4.5),(1,.005,40,.03,2),(0,.013,120,0,3),(1,.01,150,0,1),(0,.01,60,.1,6),(1,.01,300,.5,1.2),(1,.02,30,.1,3.3)]
        J+=[('harmonicity',h) for h in (H if not big else H[:2])]
    if 'cpps' in groups:
        C=[]
        for tr in ('Straight','Exponential decay'):
            for fit in ('Least squares','Robust slow'):
                C+= [((60,.002,5000,50),(1,.02,.0005,60,330,.05,.001,0,tr,fit)),((60,.002,5000,50),(0,.01,.001,60,330,.05,.001,.05,tr,fit)),((100,.005,8000,100),(1,0,0,75,600,.05,.003,.02,tr,fit)),((40,.01,30000,20),(0,.05,.0003,50,250,.05,.002,.012,tr,fit)),((60,.004,3000,50),(1,.1,.002,60,330,.05,.001,0,tr,fit))]
        J+=[('cpps',c) for c in (C if not big else C[:1])]
    if 'spectrum' in groups:
        J+=[('spectrum',None)]+[('spectrum',(r.random()*.6,.05+r.random()*.35)) for _ in range(3)]
    if 'voice' in groups:
        V=[(75,600,1.3,1.6,.03,.45),(50,300,1.5,2.0,.01,.3),(120,900,1.1,1.2,.1,.6)]
        J+=[('voice',(v,[(0,1)]+[((a:=r.random()*.9),a+r.random()*(1-a)*r.choice([.1,.5,1])) for _ in range(14)])) for v in (V if not big else V[:1])]
    return J
VQ=[('median_pitch','P','Get quantile: %R, 0.5, "Hertz"'),('mean_pitch','P','Get mean: %R, "Hertz"'),('sd_pitch','P','Get standard deviation: %R, "Hertz"'),('min_pitch','P','Get minimum: %R, "Hertz", "parabolic"'),('max_pitch','P','Get maximum: %R, "Hertz", "parabolic"'),
 ('periods','T','Get number of periods: %R, %L'),('mean_period','T','Get mean period: %R, %L'),('sd_period','T','Get stdev period: %R, %L'),('jitter_local','T','Get jitter (local): %R, %L'),('jitter_local_absolute','T','Get jitter (local, absolute): %R, %L'),('jitter_rap','T','Get jitter (rap): %R, %L'),('jitter_ppq5','T','Get jitter (ppq5): %R, %L'),('jitter_ddp','T','Get jitter (ddp): %R, %L'),
 ('shimmer_local','S','Get shimmer (local): %R, %L, %A'),('shimmer_local_db','S','Get shimmer (local_dB): %R, %L, %A'),('shimmer_apq3','S','Get shimmer (apq3): %R, %L, %A'),('shimmer_apq5','S','Get shimmer (apq5): %R, %L, %A'),('shimmer_apq11','S','Get shimmer (apq11): %R, %L, %A'),('shimmer_dda','S','Get shimmer (dda): %R, %L, %A')]
def script(f,J,w):
    o=['file$ = "%s"'%f,'s = Read from file: file$','if numberOfSelected ("Sound") <> 1','exitScript: "not one sound"','endif','d = Get total duration','writeFileLine: "%s/dur", d'%w]
    def save(cls,i): o.extend([f'if numberOfSelected ("{cls}") = 1',f'Save as short text file: "{w}/{i}"','Remove','endif'])
    pcg={}
    for i,(k,d) in enumerate(J):
        o.append('selectObject: s')
        if k=='pitch': o.append('nocheck '+praat_pitch(d)); save('Pitch',i)
        elif k=='formants': o.append('nocheck To Formant (burg): '+', '.join(map(str,d))); save('Formant',i)
        elif k=='intensity': o.append(f'nocheck To Intensity: {d[0]}, {d[1]}, "{"yes" if d[2] else "no"}"'); save('Intensity',i)
        elif k=='harmonicity': o.append(f'nocheck To Harmonicity ({"cc" if d[0] else "ac"}): {d[1]}, {d[2]}, {d[3]}, {d[4]}'); save('Harmonicity',i)
        elif k=='cpps':
            g,c=d
            if g not in pcg:
                pcg[g]=f'pcg{len(pcg)}'; v=pcg[g]
                o+=[f'{v} = 0','nocheck To PowerCepstrogram: '+', '.join(map(str,g)),'if numberOfSelected ("PowerCepstrogram") = 1',f'{v} = selected ("PowerCepstrogram")','endif']
            v=pcg[g]; q=f'"{"yes" if c[0] else "no"}", {c[1]}, {c[2]}, {c[3]}, {c[4]}, {c[5]}, "parabolic", {c[6]}, {c[7]}, "{c[8]}", "{c[9]}"'
            o+=[f'if {v} <> 0',f'selectObject: {v}','x = undefined',f'x = nocheck Get CPPS: {q}',f'writeFileLine: "{w}/{i}", x','endif']
        elif k=='spectrum':
            a,b=(0,'d') if d is None else (f'{d[0]!r}*d',f'{d[0]+d[1]!r}*d')
            o+=[f'p = Extract part: {a}, {b}, "rectangular", 1, "no"','nocheck To Spectrum: "yes"','if numberOfSelected ("Spectrum") = 1',f'Save as short text file: "{w}/{i}"','a = nocheck Get centre of gravity: 2','b = nocheck Get standard deviation: 2','c = nocheck Get skewness: 2','g = nocheck Get kurtosis: 2',f'writeFileLine: "{w}/{i}.m", a, " ", b, " ", c, " ", g','Remove','endif','removeObject: p']
        elif k=='voice':
            v,R=d
            o+=['nocheck '+praat_pitch(pitch('raw-cc',floor=v[0],ceil=v[1],sil=v[4],voi=v[5])[1]),'if numberOfSelected ("Pitch") = 1','p = selected ("Pitch")','selectObject: s, p','t = To PointProcess (cc)',f'writeFile: "{w}/{i}"']
            for a,b in R:
                o+=[f'a = {a!r}*d',f'b = {b!r}*d']
                for n,sel,q in VQ:
                    q=q.replace('%R','a, b').replace('%L',f'{0.8/v[1]!r}, {1.25/v[0]!r}, {v[2]}').replace('%A',str(v[3]))
                    o+=['selectObject: '+{'P':'p','T':'t','S':'s, t'}[sel],'x = '+q,f'appendFile: "{w}/{i}", x, " "']
                o+=['selectObject: s, p, t',f'r$ = Voice report: a, b, {v[0]}, {v[1]}, {v[2]}, {v[3]}, {v[4]}, {v[5]}',
                 'x = extractNumber (r$, "Number of pulses: ")',f'appendFile: "{w}/{i}", x, " "','x = extractNumber (r$, "Number of voice breaks: ")',f'appendFile: "{w}/{i}", x, " "',
                 'l$ = extractLine$ (r$, "Fraction of locally unvoiced frames: ")','x = extractNumber (l$, "(")','y = extractNumber (l$, " / ")',f'appendFile: "{w}/{i}", x, " ", y, " "',
                 'x = extractNumber (r$, "Mean harmonics-to-noise ratio: ")',f'appendFile: "{w}/{i}", x, " "','x = extractNumber (r$, "Mean autocorrelation: ")',f'appendFileLine: "{w}/{i}", x']
            o+=['removeObject: p, t','endif']
    return '\n'.join(o)+'\n'
def cli(k,d,f,dur,w,i):
    P=[PRAATRS]
    b=lambda x:'true' if x else 'false'
    if k=='pitch': return [cli_pitch(d)]
    if k=='formants': return [['formants','--max-formants',d[1],'--ceiling',d[2],'--window-length',d[3],'--pre-emphasis-from',d[4]]+(['--time-step',d[0]] if d[0] else [])]
    if k=='intensity': return [['intensity','--floor',d[0],'--subtract-mean',b(d[2])]+(['--time-step',d[1]] if d[1] else [])]
    if k=='harmonicity': return [['harmonicity','--cross-correlation',b(d[0]),'--time-step',d[1],'--floor',d[2],'--silence-threshold',d[3],'--periods-per-window',d[4]]]
    if k=='cpps':
        g,c=d; return [['cpps','--floor',g[0],'--time-step',g[1],'--max-frequency',g[2],'--pre-emphasis-from',g[3],'--subtract-trend-before-smoothing',b(c[0]),'--time-averaging',c[1],'--quefrency-averaging',c[2],'--peak-floor',c[3],'--peak-ceiling',c[4],'--tolerance',c[5],'--trend-from',c[6],'--trend-to',c[7],'--trend','straight' if c[8]=='Straight' else 'exponential-decay','--robust-fit',b(c[9]!='Least squares')]]
    if k=='spectrum':
        r=[] if d is None else ['--from',repr(d[0]*dur),'--to',repr((d[0]+d[1])*dur)]
        return [['spectrum']+r,['spectrum','--moments']+r]
    if k=='voice':
        v,R=d; o=[]
        json_tg=f'{w}/{i}.TextGrid'
        # each range separately, but in one process through --from/--to
        return [['voice','--floor',v[0],'--ceiling',v[1],'--max-period-factor',v[2],'--max-amplitude-factor',v[3],'--silence-threshold',v[4],'--voicing-threshold',v[5],'--from',repr(a*dur),'--to',repr(b*dur)] for a,b in R]
class R:
    def __init__(s): s.n=0; s.bad=[]; s.worst=0
stats=collections.defaultdict(R); diffs=[]
def compare(name,k,d,praat,outs,add):
    """praat: path, outs: list of CompletedProcess"""
    A=lambda q,o,p,tol,rel,where: add(q,o,p,tol,rel,where)
    exists=os.path.exists(praat)
    fail=outs[0].returncode!=0
    if not exists or fail:
        if exists!=(not fail): add('refusal','ok' if not fail else outs[0].stderr.strip()[:200],'ok' if exists else 'refused',0,None,'')
        else: add('refusal',0,0,0,False,'')
        return
    rows=[l.split(',') for l in outs[0].stdout.splitlines()]; H,rows=rows[0],rows[1:]
    val=lambda x: nan if x=='' else float(x)
    if k in('pitch','formants'):
        v=nums(praat); xmin,xmax,nx,dx,x1=v[:5]; nx=int(nx)
        add('frames',len(rows),nx,0,False,'')
        if len(rows)!=nx: return
        p=7 if k=='pitch' else 6
        for i in range(nx):
            r=[val(x) for x in rows[i][1:]]; add('time',r[0],x1+i*dx,1e-9,False,i)
            if k=='pitch':
                n=int(v[p+1]); F,S=v[p+2],v[p+3]; I=v[p]; p+=2+2*n
                if not(0<F<v[5]): F=nan      # voiceless
                if math.isnan(F)!=math.isnan(r[1]): add('voicing',r[1],F,0,False,i)
                else:
                    add('voicing',0,0,0,False,i)
                    if not math.isnan(F): add('pitch Hz',r[1],F,1e-6,True,i)
                add('strength',r[2],S,1e-6,False,i)
            else:
                n=int(v[p+1]); fb=v[p+2:p+2+2*n]; p+=2+2*n
                ours=[x for x in r[1:] if not math.isnan(x)]
                add('formant count',len(ours)//2,min(n,(len(r)-1)//2),0,False,i)
                if len(ours)//2==n:
                    for j in range(n): add('formant Hz',ours[2*j],fb[2*j],1e-6,True,(i,j+1)); add('bandwidth',ours[2*j+1],fb[2*j+1],1e-5,True,(i,j+1))
    elif k in('intensity','harmonicity'):
        v=nums(praat); nx=int(v[2]); z=v[10:]; add('frames',len(rows),nx,0,False,'')
        if len(rows)!=nx or len(z)!=nx: 
            if len(z)!=nx: add('harness',len(z),nx,0,False,''); 
            return
        m=max(z) if z else 0
        for i in range(nx):
            o=val(rows[i][2]); add('time',float(rows[i][1]),v[4]+i*v[3],1e-9,False,i)
            if k=='intensity': add('intensity dB',max(o,m-100),max(z[i],m-100),1e-6,False,i)
            else:
                o=-200 if math.isnan(o) else o
                add('hnr silent' if (o==-200)!=(z[i]==-200) else 'hnr dB',o,z[i],1e-5,False,i)
    elif k=='cpps':
        x=open(praat).read().strip(); x=nan if 'undef' in x else float(x)
        add('cpps '+('robust' if d[1][9]!='Least squares' else 'ls'),val(rows[0][-1]),x,1e-4,False,'')
    elif k=='spectrum':
        v=nums(praat); nx=int(v[2]); dx=v[3]; z=v[10:]; add('frames',len(rows),nx,0,False,'')
        if len(rows)!=nx: return
        q=[]
        for i in range(nx):
            e=2*(z[i]**2+z[nx+i]**2)
            q.append(e)
        # energy density per Hz: 2|X|^2 dt-normalised by duration -> compare up to Praat's definition by offset
        P=[10*math.log10(e) if e>0 else -400 for e in q]; O=[val(r[2]) for r in rows]
        m=max(P); off=sorted(o-p for o,p in zip(O,P) if not math.isnan(o) and p>m-60); off=off[len(off)//2] if off else 0
        m=max(P)
        for i in range(nx): add('spectrum dB',max(-1e9 if math.isnan(O[i]) else O[i]-off,m-100),max(P[i],m-100),1e-6,False,i)
        M=[nan if 'undef' in x else float(x) for x in open(praat+'.m').read().split()]
        o=[val(x) for x in outs[1].stdout.splitlines()[1].split(',')[1:]]
        for n,a,b in zip(('cog','sd','skew','kurt'),o,M): add('moment '+n,a,b,1e-6,True,'')
    elif k=='voice':
        L=[l.split() for l in open(praat).read().splitlines()]
        for j,(o,l) in enumerate(zip(outs,L)):
            l=[nan if 'undef' in x else float(x) for x in l]
            if o.returncode: add('voice refused',o.stderr[:200],'ok',0,None,j); continue
            h,r=[x.split(',') for x in o.stdout.splitlines()]; r=dict(zip(h,map(val,r[1:] if False else [x if n not in('file',) else 'nan' for n,x in zip(h,r)])))
            for (n,_,_),p in zip(VQ,l):
                tol=1e-6 if 'pitch' in n else 1e-5
                if n=='sd_pitch': add(n,r[n]/l[1],p/l[1],1e-6,False,(j,d[1][j]))
                else: add(n,r[n],p,tol if n!='periods' else 0,n!='periods',(j,d[1][j]))
            pu,br,un,fr,hnr,ac=l[len(VQ):]
            add('pulses',r['pulses'],pu if r['pulses'] else 0,0,False,j); add('voice breaks',r['voice_breaks'],br,0,False,j)
            add('unvoiced fraction',r['unvoiced_fraction'],un/fr if fr else nan,1e-12,False,j)
            add('hnr report',r['mean_hnr_db'],hnr,6e-4,False,j); add('autocorr report',r['mean_autocorrelation'],ac,6e-7,False,j)
def one(f,groups):
    name=os.path.basename(f)[:-4]; big=os.path.getsize(f)>1200000
    J=jobs_for(name,groups,big); w=tempfile.mkdtemp(dir=T+'/work'); res=[]
    try:
        open(w+'/s.praat','w').write(script(f,J,w))
        p=sh([PRAAT,'--FULL-TRUST','--run',w+'/s.praat'],1500)
        if p.returncode or not os.path.exists(w+'/dur'): return name,[('PRAAT FAILED',p.stderr[-600:],'','','','')],{}
        dur=float(open(w+'/dur').read()); st={}
        for i,(k,d) in enumerate(J):
            outs=[]
            for c in cli(k,d,f,dur,w,i):
                try: outs.append(sh([PRAATRS]+[str(x) for x in c]+['--jobs','2',f],300))
                except subprocess.TimeoutExpired: outs.append(subprocess.CompletedProcess(c,99,'','TIMEOUT'))
            for o in outs:
                if o.returncode not in(0,1) or 'panick' in o.stderr: res.append(('CRASH',k,str(d),o.stderr[-400:],o.returncode,''))
            def add(q,o,p,tol,rel,where):
                key=k+': '+q; s=st.setdefault(key,[0,0,0.]); s[0]+=1
                if rel is None: s[1]+=1; res.append((key,str(d),where,o,p,'refusal')); return
                if (o!=o and p!=p) or o==p: return
                e=abs(o-p); e=e/abs(p) if rel and p else e
                if e!=e: e=float('inf')
                s[2]=max(s[2],e if e<1e300 else 0)
                if not e<=tol: s[1]+=1; res.append((key,str(d),where,o,p,e/tol if tol else 'exact'))
            try: compare(name,k,d,f'{w}/{i}',outs,add)
            except Exception as e:
                import traceback; res.append(('HARNESS',k,str(d),traceback.format_exc()[-120:],'',''))
            if os.path.exists(f'{w}/{i}'): os.remove(f'{w}/{i}')
        return name,res,st
    finally: shutil.rmtree(w)
if __name__=='__main__':
    pat=sys.argv[3] if len(sys.argv)>3 else '.'; groups=(sys.argv[4] if len(sys.argv)>4 else 'pitch,formants,intensity,harmonicity,cpps,spectrum,voice').split(',')
    F=[f for f in sorted(glob.glob(sys.argv[1]+'/*.wav')) if re.search(pat,os.path.basename(f))]
    tot={}; allres={}
    with cf.ThreadPoolExecutor(int(os.environ.get('W','5'))) as ex:
        for name,res,st in ex.map(lambda f:one(f,groups),F):
            allres[name]=res
            for k,(n,b,w) in st.items(): t=tot.setdefault(k,[0,0,0.,'']); t[0]+=n;t[1]+=b; 
            for k,(n,b,w) in st.items():
                if w>tot[k][2]: tot[k][2]=w; tot[k][3]=name
            by=collections.Counter((r[0],r[1]) for r in res)
            print(name,'bad:',len(res),dict(list(by.items())[:4]) if res else '',flush=True)
    print(); 
    for k,t in sorted(tot.items()): print(f'{k:40s} n={t[0]:9d} bad={t[1]:6d} worst={t[2]:.3g} {t[3]}')
    print('files',len(F),'values',sum(t[0] for t in tot.values()))
    json.dump(allres,open(sys.argv[2],'w'),default=str)
