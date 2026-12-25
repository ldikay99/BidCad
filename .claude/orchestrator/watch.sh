#!/bin/bash
# Ends (and so tells) when an agent whose last word was a tool call has got no answer for 20 minutes: it hangs. Waiting for a job in the background does not count.
exec python3 -I - "$@" <<'P'
import json,os,sys,time
S=os.path.expanduser('~/.claude/projects/-media-dikay-Disco-F-BidCad/3bc41dee-fdac-4ba9-affe-d22f3cc7885e/subagents/')
end=time.time()+6*3600
while time.time()<end:
    for a in sys.argv[1:]:
        i,n=a.split(':'); f=S+f'agent-{i}.jsonl'; age=(time.time()-os.stat(f).st_mtime)/60
        if age<20: continue
        with open(f,'rb') as h:
            h.seek(max(0,os.path.getsize(f)-400000)); rows=h.read().decode('utf-8','replace').split('\n')
        last=None
        for r in rows:
            try: d=json.loads(r)
            except ValueError: continue
            if d.get('type') in('assistant','user'): last=d
        c=(last or {}).get('message',{}).get('content')
        if last and last['type']=='assistant' and isinstance(c,list) and any(x.get('type')=='tool_use' for x in c):
            print(f'HANGS: {n} ({i}), {age:.0f} minutes, on: '+str([x.get('input') for x in c if x.get('type')=='tool_use'])[:400]); sys.exit()
    time.sleep(60)
print('six hours over, nothing hung')
P
