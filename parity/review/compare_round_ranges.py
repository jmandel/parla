"""voice, cpps and spectrum on ranges with round ends."""
import sys
sys.argv,av=[sys.argv[0]],sys.argv
import compare_cli as cmp
from compare_cli import *
def jobs(name,groups,big):
    r=random.Random('q'+name); f=glob.glob(av[1]+'/'+name+'.wav')[0]; dur=json.loads(sh([PRAATRS,'intensity','--floor','2000','--format','json',f]).stdout)[0]['to']; R=[]
    for _ in range(30):
        k=r.choice([1,2]); a,b=sorted((round(r.random()*dur,k),round(r.random()*dur,k)))
        if b>a and b/dur*dur==b and a/dur*dur==a: R.append((a/dur,b/dur))
    return [('voice',((75,600,1.3,1.6,.03,.45),R)),('voice',((50,300,1.3,1.6,.03,.45),R))]+[('spectrum',(a,b-a)) for a,b in R[:8]]
cmp.jobs_for=jobs
tot={}
for f in sorted(glob.glob(av[1]+'/*.wav')):
    if re.search('x_sa1|long|x_trn|x_chain|x_aaaa',f): continue
    name,res,st=one(f,())
    if res: print(name,collections.Counter(x[0] for x in res),[str(x)[:200] for x in res[0]])
    for k,(n,b,w) in st.items(): t=tot.setdefault(k,[0,0,0.]); t[0]+=n;t[1]+=b;t[2]=max(t[2],w)
print(sum(t[0] for t in tot.values()),'values, bad',{k:t for k,t in tot.items() if t[1]})
