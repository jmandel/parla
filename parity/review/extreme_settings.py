import os,subprocess,random,json,sys,time,resource
T=os.environ['REVIEW']; P=T+'/target/release/praatrs'
r=random.Random(int(sys.argv[1])); end=time.time()+float(sys.argv[2])
F=[T+'/audio/'+x+'.wav' for x in ('v8k','tiny','x_heed','stereo_diff','click','v96k_f32')]
num=['0','-1','1e-300','1e-9','1e-6','1e-4','0.001','0.01','0.5','1','2','3.3','10','50','99.9','1000','22050','1e5','1e6','1e9','1e18','1e300','inf','-inf','nan','1e-320','4294967296','18446744073709551615']
O={}
for c in ('pitch','formants','intensity','harmonicity','voice','cpps','spectrum','measure'):
    h=subprocess.run([P,c,'--help'],capture_output=True,text=True).stdout
    import re; O[c]=[(m.group(1),m.group(2)) for m in re.finditer(r'--([a-z-]+) <([A-Za-z|]+)>',h) if m.group(1) not in('format','jobs','tier','textgrid')]
n=0; bad=0; peak=(0,''); slow=(0,'')
import collections; codes=collections.Counter()
while time.time()<end:
    c=r.choice(list(O)); a=[c]
    for o,k in r.sample(O[c],min(len(O[c]),r.choice([1,1,2,3]))) if O[c] else []:
        v='true' if k.startswith('true') and r.random()<.5 else 'false' if k.startswith('true') else r.choice(['raw-ac','raw-cc','filtered-cc','filtered-ac']) if 'method' in o else r.choice(['straight','exponential-decay']) if k=='NAME' else r.choice(num)
        a+=[f'--{o}={v}']
    f=r.choice(F); t=time.time()
    try: p=subprocess.run(['/usr/bin/time','-f','MEM %M']+[P]+a+['--jobs','2',f] if False else ['bash','-c','ulimit -v 12000000; exec "$@"','x',P]+a+['--jobs','2',f],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True,timeout=20)
    except subprocess.TimeoutExpired: bad+=1; print('HANG>20s',' '.join(a),f.split('/')[-1],flush=True); continue
    d=time.time()-t; n+=1; codes[p.returncode]+=1
    if d>slow[0]: slow=(d,' '.join(a)+' '+f.split('/')[-1])
    if p.returncode not in(0,1,2) or 'panick' in p.stderr or 'alloc' in p.stderr: bad+=1; print('BAD',p.returncode,' '.join(a),f.split('/')[-1],p.stderr[-200:].replace('\n',' '),flush=True)
print(n,'runs',bad,'bad',dict(codes),'slowest',slow)
print('max child rss MB',resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss//1024)
