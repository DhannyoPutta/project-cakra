"""What guesses without any thought would score. Needs results/alone.json, or makes it with --again."""
import sys,json,os,statistics
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); import cases,measure,check
D=measure.HERE+'/data/'; U=.52
f=measure.HERE+'/results/alone.json'
if not os.path.exists(f) or '--again' in sys.argv:
    base=statistics.median(check.cpu("SET threads=4; CREATE TABLE x AS SELECT 1 AS x; SELECT 'x', count(*) FROM x;",check.tempfile.mktemp(prefix='alone-'))[0] for _ in range(15))
    T={n:max(0,statistics.median(check.case(s)[0] for _ in range(3))-base) for n,s in cases.CASES.items()}
    json.dump(T,open(f,'w')); print('base',base)
T=json.load(open(f)); W={n:t/U*1e9 for n,t in T.items()}
size={n:sum(os.path.getsize(D+i) for i in {i for q,x in s.values() for i in x if '.' in i}) for n,s in cases.CASES.items()}
g=json.load(open(measure.HERE+'/targets.json'))
sm=cases.SMALL; print('small MB:',sorted(round(W[n]/1e6) for n in sm)); print('large',sorted(round(W[n]/1e6) for n in cases.LARGE))
mean=sum(W[n] for n in sm)/len(sm); med=statistics.median(W[n] for n in sm)
def fit(c,k): return {n:c+k*size[n] for n in W}
G={'nothing':fit(0,0),'size of files':fit(0,1),'5x size':fit(0,5),'10x size':fit(0,10),'median for all':fit(med,0),'mean for all':fit(mean,0),
 '50MB+10x':fit(50e6,10),'50MB+20x':fit(50e6,20),'100MB+10x':fit(1e8,10),'truth/1.5':{n:w/1.5 for n,w in W.items()},'truth':W}
best=min(((sum(not r[3] for r in measure.judge({n:dict(price=c+k*size[n],at_least=False,work=W[n]) for n in W},sm,g)),c,k) for c in (0,2e7,4e7,6e7,8e7,1e8,1.3e8) for k in (0,1,2,5,8,12,16,20,30)))
print('best line',best); G['best line']=fit(best[1],best[2])
for k,p in G.items():
    r=measure.judge({n:dict(price=p[n],at_least=False,work=W[n]) for n in W},sm,g); print(f'{k:<16}',sum(x[3] for x in r),'of',len(r),[x[1]+('' if x[3] else ' X') for x in r])
