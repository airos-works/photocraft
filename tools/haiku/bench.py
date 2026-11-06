#!/usr/bin/env python3
"""PhotoCraft main-path timings over the control channel (run on the target).

Open a RAW (Camera Raw dialog: open-to-preview, preview re-develops, commit), then on a
24 MP 8-bit document: paint strokes, Gaussian Blur, Unsharp Mask, opacity changes. Each
sample is the command's round trip plus the next frame (ui.inspect runs in the next frame).
"""
import argparse, json, socket, statistics, time
from pathlib import Path


def main():
    p = argparse.ArgumentParser()
    p.add_argument('--token-file', type=Path, required=True)
    p.add_argument('--port', type=int, default=7878)
    p.add_argument('--raw', default='raw.arw')
    p.add_argument('--report', type=Path, required=True)
    p.add_argument('--skip-raw', action='store_true')
    a = p.parse_args()
    conn = socket.create_connection(('127.0.0.1', a.port), timeout=600)
    io = conn.makefile('rwb')
    seq = 0

    def call(method, params=None):
        nonlocal seq
        seq += 1
        io.write((json.dumps({'id': seq, 'method': method, 'params': params or {}}) + '\n').encode())
        io.flush()
        r = json.loads(io.readline(64 << 20))
        if not r.get('ok'):
            raise RuntimeError(f'{method} {params}: {r.get("error")}')
        return r.get('result')

    def cmd(c, **params):
        return call('engine.execute', {'command': c, 'params': params})

    def timed(f):
        t = time.perf_counter()
        f()
        ins = call('ui.inspect')
        return (time.perf_counter() - t) * 1000, ins

    call('auth', {'token': a.token_file.read_text().strip()})
    call('ui.resize', {'width': 1400, 'height': 900})
    rep = {}

    if not a.skip_raw:
        t = time.perf_counter()
        call('app.open', {'path': a.raw})
        ins = call('ui.inspect')
        rep['rawOpenMs'] = (time.perf_counter() - t) * 1000
        t = time.perf_counter()
        call('ui.menu.invoke', {'id': 'filter.cameraRaw'})
        while True:
            ins = call('ui.inspect')
            cr = ins.get('cameraRaw')
            if cr and not cr.get('previewPending') and cr.get('previewRevision', 0) > 0:
                break
            if time.perf_counter() - t > 120:
                raise RuntimeError(f'camera raw timeout {cr}')
            time.sleep(0.02)
        rep['cameraRawOpenMs'] = (time.perf_counter() - t) * 1000
        rep['rawProxy'] = cr.get('proxy')
        rep['rawSource'] = cr.get('sourceSize')
        samples = []
        settings = [{'exposure': 0.5}, {'exposure': -0.3}, {'contrast': 20}, {'temperature': 6000}, {'saturation': 15},
                    {'exposure': 0.2}, {'highlights': -30}, {'vibrance': 25}, {'contrast': -10}, {'exposure': 0.0}]
        for s in settings:
            rev = cr['previewRevision']
            t = time.perf_counter()
            call('ui.menu.invoke', {'id': 'filter.cameraRaw', 'params': {'ui': {'set': s}}})
            while True:
                cr = call('ui.inspect')['cameraRaw']
                if cr['previewRevision'] != rev and not cr['previewPending']:
                    break
                if time.perf_counter() - t > 20:
                    raise RuntimeError(f'preview timeout {s}')
                time.sleep(0.005)
            samples.append({'set': s, 'ms': (time.perf_counter() - t) * 1000, 'renderMs': cr['renderMs'], 'developMs': cr['developMs'], 'backend': cr['developBackend']})
        rep['cameraRawPreview'] = samples
        rep['cameraRawPreviewMedianMs'] = statistics.median(x['ms'] for x in samples)
        rep['cameraRawDevelopMedianMs'] = statistics.median(x['developMs'] for x in samples)
        t = time.perf_counter()
        call('ui.menu.invoke', {'id': 'filter.cameraRaw', 'params': {'ui': {'set': {'exposure': 0.4, 'contrast': 10}}}})
        try:
            call('ui.menu.invoke', {'id': 'filter.cameraRaw', 'params': {'ui': {'commit': True}}})
            call('ui.inspect')
            rep['cameraRawApplyMs'] = (time.perf_counter() - t) * 1000
        except RuntimeError as e:
            rep['cameraRawApplyError'] = str(e)
            call('ui.menu.invoke', {'id': 'filter.cameraRaw', 'params': {'ui': {'cancel': True}}})
        a.report.write_text(json.dumps(rep, indent=2) + '\n')

    cmd('file.new', width=6000, height=4000, depth=8, background='#ddeeff', name='bench')
    cmd('layer.new.layer', name='fill')
    cmd('edit.fill', color='#c67429')
    cmd('layer.new.layer', name='Paint', mode='Multiply')
    cmd('view.fitOnScreen')
    call('ui.inspect')
    strokes = []
    for i in range(12):
        pts = [[300 + i * 400, 300, 1], [600 + i * 350, 2000, 0.8], [200 + i * 420, 3700, 0.6]]
        ms, ins = timed(lambda: cmd('paint.stroke', points=pts, size=120 + i * 10, hardness=0.6, color='#2255aa', seed=i))
        strokes.append({'ms': ms, 'composite': ins['perf']['timings'].get('compositeMs'), 'upload': ins['perf']['timings'].get('uploadMs')})
    rep['paintStroke'] = strokes[2:]
    rep['paintStrokeMedianMs'] = statistics.median(x['ms'] for x in strokes[2:])
    big = []
    for i in range(6):
        pts = [[100, 100 + i * 600, 1], [5900, 3900 - i * 600, 1]]
        ms, _ = timed(lambda: cmd('paint.stroke', points=pts, size=600, hardness=0.3, color='#aa3322', seed=40 + i))
        big.append(ms)
    rep['bigStrokeMedianMs'] = statistics.median(big[1:])
    op = []
    for i in range(10):
        ms, ins = timed(lambda: cmd('layer.setProps', opacity=0.55 if i % 2 else 0.85))
        op.append(ms)
    rep['opacityMedianMs'] = statistics.median(op[2:])
    rep['gpuInfo'] = ins['perf']['timings'].get('gpuInfo')
    rep['gpuCanvas'] = ins['perf']['timings'].get('gpu')
    for name, c, params in [('gaussianBlur', 'filter.blur.gaussianBlur', {'radius': 25}),
                            ('unsharpMask', 'filter.sharpen.unsharpMask', {'amount': 120, 'radius': 3, 'threshold': 2}),
                            ('addNoise', 'filter.noise.addNoise', {'amount': 10})]:
        ts = []
        for i in range(3):
            try:
                ms, _ = timed(lambda: cmd(c, **params))
            except RuntimeError as e:
                rep[name + 'Error'] = str(e)
                break
            ts.append(ms)
            cmd('edit.undo')
        if ts:
            rep[name + 'Ms'] = ts
            rep[name + 'MedianMs'] = statistics.median(ts)
    a.report.write_text(json.dumps(rep, indent=2) + '\n')
    print(json.dumps({k: v for k, v in rep.items() if k.endswith('Ms') or k.endswith('MedianMs')}, indent=1))


if __name__ == '__main__':
    main()
