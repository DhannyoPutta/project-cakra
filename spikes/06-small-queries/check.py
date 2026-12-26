"""Runs each case with the duckdb program alone, without Cakrawala: does it work, and how many rows come out."""
import sys,os,subprocess,json,shutil,tempfile
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); import cases,measure
os.sched_setaffinity(0,range(4)); D=measure.HERE+'/data'
def cpu(sql,db):
    a=measure.used(); p=subprocess.run(['duckdb','-no-agent','-csv',db],input=sql,capture_output=True,text=True,timeout=110)
    return measure.used()-a,p
def case(steps,threads=4):
    d=tempfile.mkdtemp(prefix='alone-'); db=d+'/x.duckdb'
    sql=f"SET threads={threads}; SET memory_limit='3GB';\n"
    for n,(q,i) in steps.items():
        for f in i:
            if '.' in f: sql+=f"CREATE OR REPLACE VIEW {f.split('.')[0]} AS FROM read_{'csv' if f.endswith('.csv') else 'parquet'}('{D}/{f}');\n"
        sql+=f'CREATE TABLE {n} AS ({q});\n'
    sql+=''.join(f"SELECT '{n}', count(*) FROM {n};\n" for n in steps)
    t,p=cpu(sql,db); size=os.path.getsize(db); shutil.rmtree(d)
    return t,size,p
if __name__=='__main__':
    base=sorted(cpu("SET threads=4; CREATE TABLE x AS SELECT 1 AS x;",tempfile.mktemp(prefix='alone-'))[0] for _ in range(9))[4]
    print('base',base); out={}
    for n,s in cases.CASES.items():
        t,size,p=case(s); out[n]=max(t-base,0)
        print(f'{n:<34}{t-base:7.3f}s {size/1e6:7.1f}MB',p.stdout.replace('\n',' ').replace('count_star()',''),p.stderr[:300],flush=True)
    json.dump(out,open(measure.HERE+'/results/alone.json','w'))
