"""praatrs measure --tier over random intervals and points, against Praat's queries. usage: compare_measure.py AUDIODIR OUT.json [pattern]"""
import sys,os,glob,re,json,random,collections,tempfile,shutil,concurrent.futures as cf
sys.argv,av=[sys.argv[0]],sys.argv
from compare_cli import *
SETS=[ # pitch args, formant, intensity, harmonicity
 (pitch('filtered-ac')[1],(0,5,5500,.025,50),(100,0,1),(1,.01,75,.1,1)),
 (pitch('raw-ac',floor=60,ceil=400,cand=6,step=.005)[1],(.004,4.5,4700,.03,60),(60,.006,0),(0,.01,70,.05,4.5)),
 (pitch('raw-cc',floor=100,ceil=700,acc=1)[1],(0,3.5,4000,.02,50),(200,0,1),(1,.004,100,.02,2))]
U=['Hertz','mel','semitones re 100 Hz','ERB']
def tg(path,dur,iv,pt):
    o=['File type = "ooTextFile"','Object class = "TextGrid"','',f'{0}',repr(dur),'<exists>','2','"IntervalTier"','"iv"','0',repr(dur),str(len(iv)-1)]
    for i in range(len(iv)-1): o+=[repr(iv[i]),repr(iv[i+1]),f'"i{i}"']
    o+=['"TextTier"','"pt"','0',repr(dur),str(len(pt))]
    for i,p in enumerate(pt): o+=[repr(p),f'"p{i}"']
    open(path,'w').write('\n'.join(o)+'\n')
def scr(f,w,iv,pt):
    o=[f's = Read from file: "{f}"']
    out=[]
    for k,(p,F,I,H) in enumerate(SETS):
        o+=['ok = 1','p = 0','f = 0','i = 0','h = 0']
        for v,c,cls in (('p',praat_pitch(p),'Pitch'),('f','To Formant (burg): '+', '.join(map(str,F)),'Formant'),('i',f'To Intensity: {I[0]}, {I[1]}, "{"yes" if I[2] else "no"}"','Intensity'),('h',f'To Harmonicity ({"cc" if H[0] else "ac"}): {H[1]}, {H[2]}, {H[3]}, {H[4]}','Harmonicity')):
            o+=['selectObject: s','nocheck '+c,f'if numberOfSelected ("{cls}") = 1',f'{v} = selected ("{cls}")','endif']
        W=f'appendFile: "{w}/m{k}", x, " "'
        o+=[f'writeFile: "{w}/m{k}"']
        def q(v,cmd): o.extend(['x = undefined',f'if {v} <> 0',f'selectObject: {v}',f'x = {cmd}','endif',W])
        for a,b in zip(iv,iv[1:]):
            r=f'{a!r}, {b!r}'
            for u in U:
                q('p',f'Get mean: {r}, "{u}"');q('p',f'Get quantile: {r}, 0.5, "{u}"');q('p',f'Get standard deviation: {r}, "{"semitones" if "semi" in u else u}"');q('p',f'Get minimum: {r}, "{u}", "parabolic"');q('p',f'Get maximum: {r}, "{u}", "parabolic"')
            for n in range(1,6):
                q('f',f'Get mean: {n}, {r}, "hertz"');q('f',f'Get quantile: {n}, {r}, "hertz", 0.5');q('f',f'Get standard deviation: {n}, {r}, "hertz"');q('f',f'Get quantile of bandwidth: {n}, {r}, "hertz", 0.5')
            q('i',f'Get mean: {r}, "energy"');q('i',f'Get minimum: {r}, "parabolic"');q('i',f'Get maximum: {r}, "parabolic"');q('h',f'Get mean: {r}')
            o.append(f'appendFileLine: "{w}/m{k}", ""')
        o+=[f'writeFile: "{w}/p{k}"','procedure_dummy = 0']; W=f'appendFile: "{w}/p{k}", x, " "'
        for t in pt:
            for u in U: o+=['x = undefined','if p <> 0','selectObject: p',f'x = Get value at time: {t!r}, "{u}", "linear"','endif',W]
            for n in range(1,6):
                for c in ('value','bandwidth'): o+=['x = undefined','if f <> 0','selectObject: f',f'x = Get {c} at time: {n}, {t!r}, "hertz", "Linear"','endif',W]
            o+=['x = undefined','if i <> 0','selectObject: i',f'x = Get value at time: {t!r}, "cubic"','endif',W]
            o.append(f'appendFileLine: "{w}/p{k}", ""')
        o+=['selectObject: s']+sum([[f'if {v} <> 0',f'removeObject: {v}','endif'] for v in 'pfih'],[])
    return '\n'.join(o)+'\n'
def one(f):
    name=os.path.basename(f)[:-4]; r=random.Random('b'+name); w=tempfile.mkdtemp(dir=T+'/work'); res=[];st={}
    try:
        j=json.loads(sh([PRAATRS,'intensity','--floor','2000','--format','json',f]).stdout or '[]')
        if not j: return name,[('NO','','','','','')],{}
        dur=j[0]['to']; n=14
        iv=[0.]+sorted(r.random()*dur for _ in range(n-1))+[dur]; pt=sorted([r.random()*dur for _ in range(20)]+[0.,dur])
        if os.environ.get('ROUND'):  # times on round numbers and on frame centres, where rounding decides what is inside
            c=[float(l.split(',')[1]) for g in ('pitch','formants','intensity','harmonicity') for l in sh([PRAATRS,g,f]).stdout.splitlines()[1:]]
            iv=sorted({0.,dur}|{x for x in [round(r.random()*dur,1) for _ in range(6)]+[round(r.random()*dur,2) for _ in range(6)]+[r.choice(c) for _ in range(10)] if 0<x<dur}); pt=sorted({r.choice(c) for _ in range(15)}|{round(r.random()*dur,1) for _ in range(9)})
            pt=[x for x in pt if x<=dur]
        tg(w+'/g.TextGrid',dur,iv,pt); open(w+'/s.praat','w').write(scr(f,w,iv,pt))
        p=sh([PRAAT,'--FULL-TRUST','--run',w+'/s.praat'],1500)
        if p.returncode: return name,[('PRAAT FAILED',p.stderr[-500:],'','','','')],{}
        def add(q,o,p,tol,rel,where):
            s=st.setdefault(q,[0,0,0.]); s[0]+=1
            if (o!=o and p!=p) or o==p: return
            e=abs(o-p); e=e/abs(p) if rel and p else e
            if e!=e: e=float('inf')
            s[2]=max(s[2],e if e<1e300 else 0)
            if not e<=tol: s[1]+=1; res.append((q,where[0],where[1:],o,p,e/tol))
        for k,(pp,F,I,H) in enumerate(SETS):
            a=['measure']; b=lambda x:'true' if x else 'false'
            cp=cli_pitch(pp)[1:]; a+=['--pitch-'+x[2:] if isinstance(x,str) and x.startswith('--') else x for x in cp]
            a+=['--formant-max-formants',F[1],'--formant-ceiling',F[2],'--formant-window-length',F[3],'--formant-pre-emphasis-from',F[4]]+(['--formant-time-step',F[0]] if F[0] else [])
            a+=['--intensity-floor',I[0],'--intensity-subtract-mean',b(I[2])]+(['--intensity-time-step',I[1]] if I[1] else [])
            a+=['--harmonicity-cross-correlation',b(H[0]),'--harmonicity-time-step',H[1],'--harmonicity-floor',H[2],'--harmonicity-silence-threshold',H[3],'--harmonicity-periods-per-window',H[4]]
            for tier,pf,times in (('iv','m',list(zip(iv,iv[1:]))),('pt','p',pt)):
                o=sh([PRAATRS]+[str(x) for x in a]+['--tier',tier,'--textgrid',w+'/g.TextGrid','--jobs','3',f])
                if 'panick' in o.stderr: res.append(('CRASH',k,o.stderr[-300:],'','',''))
                L=o.stdout.splitlines(); hd=L[0].split(',')
                P=[[nan if 'undef' in x else float(x) for x in l.split()] for l in open(f'{w}/{pf}{k}').read().splitlines()]
                if len(P)!=len(L)-1: res.append(('ROWS',k,tier,len(L)-1,len(P),''))
                for t,row,pr in zip(times,L[1:],P):
                    d=dict(zip(hd,row.split(','))); g=lambda n: nan if d[n]=='' else float(d[n])
                    it=iter(pr); wh=(k,name,t)
                    if tier=='iv':
                        for u in('hz','mel','st','erb'):
                            m=next(it); add(f'pitch_mean',g('pitch_mean_'+u),m,1e-6,True,wh+(u,)); add('pitch_median',g('pitch_median_'+u),next(it),1e-6,True,wh+(u,))
                            add('pitch_sd/mean',g('pitch_sd_'+u)/abs(m),next(it)/abs(m),1e-6,False,wh+(u,)); add('pitch_min',g('pitch_min_'+u),next(it),1e-6,True,wh+(u,)); add('pitch_max',g('pitch_max_'+u),next(it),1e-6,True,wh+(u,))
                        for n in range(1,6):
                            for c in('','_median','_sd'): add('formant'+c,g(f'f{n}{c}'),next(it),1e-6,True,wh+(n,))
                            add('bandwidth median',g(f'b{n}'),next(it),1e-5,True,wh+(n,))
                        for c in('mean','min','max'): add('intensity_'+c,g('intensity_'+c),next(it),1e-6,False,wh)
                        add('hnr_mean',g('hnr_mean'),next(it),1e-5,False,wh)
                    else:
                        for u in('hz','mel','st','erb'): add('pitch at',g('pitch_mean_'+u),next(it),1e-6,True,wh+(u,))
                        for n in range(1,6): add('formant at',g(f'f{n}'),next(it),1e-6,True,wh+(n,)); add('bandwidth at',g(f'b{n}'),next(it),1e-5,True,wh+(n,))
                        add('intensity at',g('intensity_mean'),next(it),1e-6,False,wh)
        return name,res,st
    except Exception as e:
        import traceback; return name,res+[('HARNESS',traceback.format_exc()[-300:],'','','','')],st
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
