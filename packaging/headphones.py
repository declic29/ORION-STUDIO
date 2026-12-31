"""Works out assets/headphones from the data of ASH-Toolset: python3 packaging/headphones.py <its folder> <assets/headphones>.
The steps are those of its brir_generation.py (AGPL-3.0)."""
import sys, csv, json, sqlite3, struct
import numpy as np, scipy.signal as sps
from scipy.ndimage import gaussian_filter1d
src, out = sys.argv[1], sys.argv[2]
FS = 44100; N = 65536; I = src + '/data/interim/'
POINTS = 96; GRID = np.geomspace(20, 20000, POINTS)
freqs = np.fft.rfftfreq(N, 1 / FS)
def curve(mag):  # magnitude over N//2+1 bins -> dB at the grid, 1/12 octave smoothed
    db = 20 * np.log10(np.maximum(mag, 1e-9))
    return np.interp(np.log(GRID), np.log(freqs[1:]), smooth(db, 12)[1:])
def smooth(db, fraction):
    n = len(db); li = np.geomspace(1, n - 1, n); s = np.interp(li, np.arange(n), db)
    s = gaussian_filter1d(s, sigma=n / np.log2(n - 1) / fraction / 2.5, mode='reflect')
    r = np.interp(np.arange(n), li, s); r[0] = db[0]; return r
def i8(db): return np.clip(np.round(np.asarray(db) * 4), -127, 127).astype(np.int8).tobytes()
def text(s): b = s.encode(); return struct.pack('<B', len(b)) + b
def blocks(x):  # eight bits a sample, with a scale for every 32
    x = np.pad(x, (0, -len(x) % 32)).reshape(-1, 32); m = np.abs(x).max(axis=1); m[m < 1e-9] = 1e-9
    e = np.clip(np.round(-20 * np.log10(m / 8) * 2 - 0.5), 0, 255).astype(np.uint8)   # half-decibel steps under 8
    scale = 8 * 10 ** (e.astype(float) / -40.0)
    q = np.clip(np.round(x / scale[:, None] * 127), -127, 127).astype(np.int8)
    return struct.pack('<I', len(e)) + e.tobytes() + q.tobytes()

# --- headphones
c = sqlite3.connect(src + '/data/processed/hpcf_database_ash.db')
fa = np.array([r[0] for r in c.execute('select frequency from frequency_axis order by idx')])
rows = {}
for name, sample, kind, mag in c.execute('select headphone,sample,type,mag_db from hpcf_table'):
    rows.setdefault(name.strip(), []).append((sample, kind, mag))
b = b''; n = 0
for name in sorted(rows, key=str.lower):
    r = rows[name]
    best = [x for x in r if x[0] == 'Average'] or [x for x in r if x[0].startswith('Average')][:1] or r
    db = np.mean([json.loads(x[2]) for x in best], axis=0)
    db = np.interp(np.log(GRID), np.log(fa), db)
    db -= np.mean(db[(GRID > 200) & (GRID < 2000)])
    kind = {'in-ear': 1, 'earbud': 1}.get(next((x[1] for x in r if x[1]), None), 0)
    b += text(name[:80]) + bytes([kind]) + i8(db); n += 1
open(out + '/headphones.bin', 'wb').write(struct.pack('<HH', n, POINTS) + b)
print('headphones', n, len(b))

# --- what the ear hears through headphones, and the targets
b = b''
comp = np.load(I + 'headphone_comp/headphone_ear_comp_dataset.npy')
for i in (2, 1): b += i8(curve(np.abs(np.fft.rfft(comp[i], N))))
firs = np.load(I + 'room_targets/room_targets_firs.npy')
names = [r['long_name'].strip() for r in csv.DictReader(open(I + 'room_targets/room_target_metadata.csv', encoding='utf-8-sig'))]
keep = ['Flat', 'ASH Target', 'Harman Target', 'HATS Target', 'Toole Target', 'rtings Target', 'Audio Advice Target 3db', 'Audio Advice Target 5db', 'NAD Target', 'StormAudio LCR Cinema Target']
for k in keep:
    m = curve(np.abs(np.fft.rfft(firs[names.index(k)], N))); m -= m[np.argmin(abs(GRID - 700))]; b += i8(m); print(k, m[::16].round(1))
open(out + '/curves.bin', 'wb').write(b)

# --- rooms
meta = {r['id']: r for r in csv.DictReader(open(I + 'reverberation/reverberation_metadata_v3.csv', encoding='utf-8-sig'))}
ROOMS = ['AS-027', 'AS-001', 'AS-009', 'AS-005', 'AS-053', 'AS-070', 'AS-059', 'AS-061', 'AS-033', 'AS-076', 'AS-015', 'AS-024']
LISTEN = [('TU-BERLIN/TU-FABIAN'), ('THK/THK-KU-100')]
E0 = 12  # elevation 0 of -60..60 in steps of 5
hrirs = [np.load(I + 'hrir/dh/h/' + p + '.npy')[0].astype(float) for p in LISTEN]
ANGLES = [30, 45, 60, 90]
def of(az): return 0 if az < 15 or az > 345 else 1 if az < 60 else 2 if az < 120 else 3 if az < 180 else 4 if az <= 240 else 5 if az <= 300 else 6
lf = np.load(I + 'lf_brir/lf_brir_dataset_m.npy').astype(float)
def butter(f, order, kind): return sps.butter(int(order / 2), f, fs=FS, btype=kind, output='sos')
def ff(x, sos): return sps.sosfiltfilt(sos, x, padtype='even', padlen=min(20000, x.shape[-1] - 1))
b = b''
for p, h in zip(LISTEN, hrirs):
    a = h[E0]; e = [np.sum(a[6, k] ** 2) for k in (0, 1)]; assert e[0] > e[1]
    for ang in ANGLES:
        for az in (ang // 5, (360 - ang) // 5):   # the left speaker, then the right one: the data turn to the left
            for ear in (0, 1): b += blocks(a[az, ear])
L = N
total = [len(b)]
for rid in ['', *ROOMS]:
    if rid:
        m = meta[rid]; rev = np.load(I + 'reverberation/datasets/' + rid + '.npy')[0].astype(float)
        rev = np.pad(rev, ((0, 0), (0, 0), (0, max(0, L - rev.shape[-1]))))[..., :L]
        F = np.abs(np.fft.rfft(rev[..., :10000], L))[..., int(600 * L / FS):int(1400 * L / FS)]
        rev /= 10 ** (np.mean(20 * np.log10(np.maximum(F, 1e-12))) / 20)
        fs = float(m['fade_start'] or 0); w = np.zeros(L)
        if fs > 0:
            s = int(fs * .95 / 1000 * FS); w[:s] = 1; w[s:s + 4000] = np.hanning(8000)[4000:][:max(0, min(4000, L - s))]
        else:
            s = int(L * .9); w[:s] = 1; w[s:] = np.hanning((L - s) * 2)[L - s:]
        rev *= w; f, order = float(m['f_crossover']), int(m['order_crossover'])
    else:
        rev = np.zeros((7, 2, L)); w = np.zeros(L); w[:4000] = np.hanning(8000)[4000:]; f, order = 110.0, 9
    many = rev.shape[0]
    if many not in (5, 7): raise SystemExit(rid + str(rev.shape))
    where = of if many == 7 else lambda az: 0 if az < 15 or az > 345 else 1 if az < 120 else 2 if az < 180 else 3 if az <= 240 else 4
    pairs = (1, 6, 2, 5) if many == 7 else (1, 4)
    hp, lp = butter(f, order, 'high'), butter(f, order, 'low')
    sub = np.zeros((2, L)); k = min(L, lf.shape[1]); sub[:, :k] = lf[:, :k]
    eqs = []
    for h in hrirs:
        sample = rev[1, 0].copy(); sample[:256] += h[E0, 6, 0]
        lo, hi = int(50 * L / FS), int(180 * L / FS); level = np.mean(np.abs(np.fft.rfft(sample))[lo:hi]) or 1
        s2 = sub / np.mean(np.abs(np.fft.rfft(sub[0]))[int(20 * L / FS):int(170 * L / FS)])
        # The low end is moved to where it adds up best with the room.
        a, c2 = ff(sample / level, lp), ff(s2[0], lp); quota = int(1.05 * FS / f / 2)
        best = (0, 0, 1)
        for sign in (1, -1):
            for shift in range(int(np.floor(-quota / 20) * 10), int(np.ceil(quota / 20) * 10), 10):
                x = (a + sign * np.roll(c2, shift))[:6000]; v = x.max() - x.min()
                if v > best[0]: best = (v, shift, sign)
        s2 = np.roll(s2, best[1], axis=1) * best[2]
        if best[1] < 0: s2[:, best[1]:] = 0; s2[:, :30] *= np.hanning(60)[:30]
        low = ff(s2, lp) * w
        # The mean over all directions, turned over: what makes the whole of it neutral.
        db = np.zeros(L // 2 + 1); count = 0
        Lw = np.fft.rfft(low); Rv = np.fft.rfft(rev)
        H = np.abs(sps.sosfreqz(hp, freqs, fs=FS)[1]) ** 2
        for el in range(0, 25, 2):
            for az in range(0, 72, 3):
                d = np.fft.rfft(h[el, az], L)
                t = (Rv[where(az * 5)] + d) * H / level + Lw
                db += (20 * np.log10(np.maximum(np.abs(t), 1e-9))).sum(axis=0); count += 2
        db /= count; db = smooth(np.clip(db, np.median(db) - 20, np.median(db) + 40), 6)
        db[freqs < 10] = db[np.searchsorted(freqs, 10)]; db[freqs > 19500] = db[np.searchsorted(freqs, 19499)]
        eq = curve(10 ** (-db / 20)); eqs.append((level, eq, low))
    e = sum(np.sum(rev[i] ** 2, axis=0) for i in pairs); acc = np.cumsum(e[::-1])[::-1]
    crop = int(np.argmax(acc < acc[0] * 1e-6)) if rid else 0; crop = min(crop or 0, L)
    lcrop = 13230
    b += struct.pack('<fBBI', f, order, len(pairs) // 2, crop)
    for i in pairs:
        for ear in (0, 1):
            x = rev[i, ear, :crop].copy()
            if crop: x[-1000:] *= np.linspace(1, 0, 1000)
            b += blocks(x)
    for level, eq, low in eqs:
        mean = np.mean(eq[(GRID > 300) & (GRID < 3000)])
        b += struct.pack('<ff', level, mean) + i8(eq - mean)
        for ear in (0, 1):   # it is under 300 Hz or so: every fourth sample
            x = sps.resample_poly(low[ear, :lcrop], 1, 4); x[-100:] *= np.linspace(1, 0, 100); b += blocks(x)
    print(rid, meta[rid]['label'] if rid else 'Anechoic', 'secs', crop / FS, 'eq', eqs[0][1][::12].round(1), 'bytes', len(b) - total[-1]); total.append(len(b))
open(out + '/rooms.bin', 'wb').write(b); print(len(b))
