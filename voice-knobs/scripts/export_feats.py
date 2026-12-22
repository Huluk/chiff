# Writes the recordings' features as text for voice_serve's measure: lines "id key v1 v2 ...".
import sys, pickle, numpy as np
KEYS = ['f0', 'pow_80_5k', 'band_p', 'K', 'harm_p', 'noise_p', 'hnr_bands', 'pitch_mod', 'level_mod', 'pmod2', 'lmod2',
        'vib_rate', 'rise_ms', 'air_ms', 'onset_ct', 'fall_ms', 'crest']
feats = pickle.load(open(sys.argv[1], 'rb'))
with open(sys.argv[2], 'w') as fh:
    for sid, f in feats.items():
        for k in KEYS:
            v = np.atleast_1d(np.asarray(f[k], float))
            fh.write(sid + ' ' + k + ' ' + ' '.join('nan' if not np.isfinite(x) else repr(float(x)) for x in v) + '\n')
