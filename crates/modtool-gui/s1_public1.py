import json,glob,os
f=glob.glob(r'C:/Users/vadim/.claude/projects/C--Users-vadim-Desktop-ModTool-5-5/21e1974d-*/subagents/agent-ae30c6912f743a279.jsonl')[0]
best=None
def walk(o):
    global best
    if isinstance(o,dict):
        c=o.get('command')
        if isinstance(c,str) and 's1_public1.py' in c and "<<'E'" in c and 'parts.items()' in c: best=c
        for v in o.values(): walk(v)
    elif isinstance(o,list):
        for v in o: walk(v)
for l in open(f,encoding='utf-8'):
    if 's1_public1.py' in l: walk(json.loads(l))
print(best is not None)
if best:
    i=best.index("<<'E'\n")+6; j=best.index("\nE\n",i)
    open('s1_public1.py','w',encoding='utf-8',newline='\n').write(best[i:j+1]); print(j-i)
