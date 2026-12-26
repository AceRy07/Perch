"""Perch render takibi.

Render'ın durumunu Perch'in klasöründeki küçük bir dosyaya yazar; Perch onu
okuyup ilerlemeyi gösterir. Sahneye ve ayarlara dokunmaz, hata olursa sessizce
vazgeçer. Kaldırmak için bu dosyayı silmek yeterli.
"""

import os
import re
import sys
import time

import bpy
from bpy.app.handlers import persistent

# Perch kurarken kendi klasörünü yazar.
FOLDER = "{KLASOR}"
EVERY = 0.5

job = {}
wrote_at = 0.0


def write(force=False):
    global wrote_at
    now = time.time()
    if not job or (not force and now - wrote_at < EVERY):
        return
    wrote_at = now
    try:
        if not os.path.isdir(FOLDER):
            return
        path = os.path.join(FOLDER, f"{os.getpid()}.txt")
        text = "".join(f"{k}={v}\n" for k, v in job.items())
        with open(path + ".yeni", "w", encoding="utf-8") as f:
            f.write(text)
        os.replace(path + ".yeni", path)
    except OSError:
        pass


@persistent
def started(scene, *_):
    job.clear()
    name = os.path.basename(bpy.data.filepath) or "Adsız sahne"
    animated = any(a in ("-a", "--render-anim") for a in sys.argv)
    job.update(durum="render", dosya=name, animasyon=int(animated), parca=0.0, basladi=time.time())
    job.update(kare=scene.frame_current, ilk=scene.frame_start, son=scene.frame_end, adim=scene.frame_step)
    write(True)


@persistent
def frame(scene, *_):
    if not job:
        return
    # Aynı işte ikinci kareye geçildiyse bu bir animasyondur.
    if scene.frame_current != job["kare"]:
        job["animasyon"] = 1
    job.update(kare=scene.frame_current, parca=0.0)
    write(True)


@persistent
def stats(text, *_):
    m = re.search(r"(\d+)\s*/\s*(\d+)", text) if job and "ample" in str(text) else None
    if m and int(m[2]):
        job["parca"] = round(min(int(m[1]) / int(m[2]), 1.0), 3)
        write()


@persistent
def finished(*_):
    if job:
        job.update(durum="bitti", parca=1.0)
        write(True)
        job.clear()


@persistent
def cancelled(*_):
    if job:
        job["durum"] = "iptal"
        write(True)
        job.clear()


PAIRS = (
    ("render_init", started),
    ("render_pre", frame),
    ("render_stats", stats),
    ("render_complete", finished),
    ("render_cancel", cancelled),
)


def register():
    for name, f in PAIRS:
        getattr(bpy.app.handlers, name).append(f)


def unregister():
    for name, f in PAIRS:
        handlers = getattr(bpy.app.handlers, name)
        if f in handlers:
            handlers.remove(f)
