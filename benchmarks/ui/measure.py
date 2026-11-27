#!/usr/bin/env python3
"""Profile packaged benchmark processes; no keyboard/mouse or UI automation.

Startup is process launch to a marker after two scheduled animation callbacks,
not proof of pixel presentation. RSS includes the main process and new WebKit
helpers observed in that launch; shared pages may be counted more than once.
Keep other WebKit apps idle and inspect the recorded process list for confounders.
"""
import argparse, json, os, pathlib, plistlib, queue, statistics, subprocess, threading, time

def processes():
    rows = subprocess.check_output(['ps', '-axo', 'pid=,ppid=,rss=,comm='], text=True)
    result = {}
    for line in rows.splitlines():
        parts = line.strip().split(None, 3)
        if len(parts) == 4:
            result[int(parts[0])] = dict(pid=int(parts[0]), ppid=int(parts[1]), rss_kib=int(parts[2]), command=parts[3])
    return result

def launch(bundle, label, run, output):
    info = plistlib.loads((bundle/'Contents/Info.plist').read_bytes())
    binary = bundle/'Contents/MacOS'/info['CFBundleExecutable']
    before = processes()
    nsh_log = pathlib.Path.home()/'Library/Application Support/sh.mdt.bench.nsh/logs/app.log'
    log_offset = nsh_log.stat().st_size if nsh_log.exists() else 0
    started = time.perf_counter()
    proc = subprocess.Popen([str(binary)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1, env={**os.environ,"RUST_LOG":"warn,js=info"})
    messages = queue.Queue()
    def read():
        for line in proc.stdout:
            messages.put((time.perf_counter(),line))
    threading.Thread(target=read, daemon=True).start()
    if label == 'nsh':
        def tail_log():
            nonlocal log_offset
            while proc.poll() is None:
                if nsh_log.exists():
                    with nsh_log.open() as f:
                        f.seek(log_offset)
                        chunk = f.read()
                        log_offset = f.tell()
                        for line in chunk.splitlines(keepends=True):
                            messages.put((time.perf_counter(), line))
                time.sleep(.002)
        threading.Thread(target=tail_log, daemon=True).start()
    log=[]
    try:
        deadline=started+45
        while time.perf_counter()<deadline:
            try: at,line=messages.get(timeout=.5)
            except queue.Empty:
                if proc.poll() is not None: raise RuntimeError(f'{label} exited: {log[-10:]}')
                continue
            log.append(line)
            if 'MDT_BENCH_READY' in line:
                ready_ms=(at-started)*1000
                break
        else: raise RuntimeError(f'{label} readiness timed out: {log[-10:]}')
        time.sleep(2)
        after=processes()
        owned=[v for pid,v in after.items() if pid==proc.pid or v['ppid']==proc.pid or (pid not in before and 'WebKit' in v['command'])]
        result=dict(label=label,run=run,ready_ms=ready_ms,rss_mib=sum(v['rss_kib'] for v in owned)/1024,processes=owned)
        args=['/usr/bin/footprint','--noCategories','-j',str(output/f'{label}-{run}-footprint.json')]
        for p in owned: args+=['-p',str(p['pid'])]
        footprint=subprocess.run(args,capture_output=True,text=True,timeout=30)
        (output/f'{label}-{run}-footprint.txt').write_text(footprint.stdout+footprint.stderr)
        (output/f'{label}-{run}.log').write_text(''.join(log))
        print(json.dumps({k:v for k,v in result.items() if k!='processes'}),flush=True)
        return result
    finally:
        proc.terminate()
        try: proc.wait(timeout=8)
        except subprocess.TimeoutExpired: proc.kill();proc.wait()
        time.sleep(1)

def main():
    parser=argparse.ArgumentParser();parser.add_argument('--nsh',type=pathlib.Path,required=True);parser.add_argument('--tauri',type=pathlib.Path,required=True);parser.add_argument('--runs',type=int,default=5);parser.add_argument('--out',type=pathlib.Path,required=True)
    args=parser.parse_args();args.out.mkdir(parents=True,exist_ok=True)
    results=[]
    for run in range(args.runs):
        order=[('nsh',args.nsh),('tauri',args.tauri)]
        if run%2: order.reverse()
        for label,bundle in order: results.append(launch(bundle.resolve(),label,run,args.out.resolve()))
    summary={label:{'median_ready_ms':statistics.median(r['ready_ms'] for r in results if r['label']==label),'median_rss_mib':statistics.median(r['rss_mib'] for r in results if r['label']==label)}for label in ['nsh','tauri']}
    (args.out/'results.json').write_text(json.dumps(dict(results=results,summary=summary),indent=2))
    print(json.dumps(summary,indent=2))
if __name__=='__main__': main()
