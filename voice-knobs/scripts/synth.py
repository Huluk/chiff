import subprocess, numpy as np, os
BIN = os.environ.get('VOICE_SERVE_BIN') or os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'target', 'release', 'examples', 'voice_serve')

class Synth:
    def __init__(self, binary=BIN):
        self.p = subprocess.Popen([binary], stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0)
        self.rust = os.environ.get('KNOBS_RUST') == '1'
        if self.rust:
            fr = os.environ.get('KNOBS_FR') or os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'frames')
            self.load(os.path.join(fr, 'rec-features.txt'))
    def render(self, **kw):
        line = ' '.join('%s=%s' % (k, ('%.6g' % v) if isinstance(v, float) else v) for k, v in kw.items()) + '\n'
        self.p.stdin.write(line.encode()); self.p.stdin.flush()
        hdr = b''
        while not hdr.endswith(b'\n'):
            c = self.p.stdout.read(1)
            if not c: raise RuntimeError('serve died')
            hdr += c
        hdr = hdr.decode().strip()
        if hdr.startswith('ERR'): raise ValueError(hdr)
        n = int(hdr.split()[1]); need = n * 4; buf = b''
        while len(buf) < need:
            c = self.p.stdout.read(need - len(buf))
            if not c: raise RuntimeError('serve died')
            buf += c
        return np.frombuffer(buf, dtype='<f4').astype(np.float64)
    def load(self, path):
        self.p.stdin.write(('load=%s\n' % path).encode()); self.p.stdin.flush()
        hdr = self.p.stdout.readline().decode().strip()
        if not hdr.startswith('OK'): raise ValueError(hdr)
    def measure(self, sid, **kw):
        """Renders and measures in voice_serve; the distance dict to recording sid, or None."""
        line = ' '.join('%s=%s' % (k, ('%.6g' % v) if isinstance(v, float) else v) for k, v in kw.items()) + ' measure=%s\n' % sid
        self.p.stdin.write(line.encode()); self.p.stdin.flush()
        hdr = self.p.stdout.readline().decode().strip()
        if hdr.startswith('ERR'): raise ValueError(hdr)
        body = hdr[5:]
        if body == 'null': return None
        import json
        d = json.loads(body)
        return {k: (np.array(v) if isinstance(v, list) else v) for k, v in d.items()}
    def close(self):
        try: self.p.stdin.close(); self.p.wait(timeout=5)
        except Exception: self.p.kill()
