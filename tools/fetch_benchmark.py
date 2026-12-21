"""Build a small *public* benchmark that imitates a personal photo library.

We cannot look at the real user's photos, so thresholds and the taxonomy are
tuned on public datasets pulled through the Hugging Face dataset viewer API.

    python tools/fetch_benchmark.py cats   # -> .testdata/cats/<category>/*.jpg
    python tools/fetch_benchmark.py faces  # -> .testdata/faces/<person>/*.jpg (LFW)
"""
from __future__ import annotations

import io
import json
import random
import sys
import time
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / ".testdata"
API = "https://datasets-server.huggingface.co"
PER_CAT = 24
random.seed(7)


CACHE = OUT / "api-cache"


def get_json(url: str, tries: int = 8):
    import hashlib

    cf = CACHE / (hashlib.sha1(url.encode()).hexdigest() + ".json")
    if cf.exists():
        return json.loads(cf.read_text())
    d = _get_json(url, tries)
    CACHE.mkdir(parents=True, exist_ok=True)
    cf.write_text(json.dumps(d))
    return d


def _get_json(url: str, tries: int):
    for i in range(tries):
        try:
            time.sleep(0.6)  # be polite: the viewer API rate-limits bursts
            with urllib.request.urlopen(url, timeout=60) as r:
                return json.load(r)
        except Exception as e:  # noqa: BLE001
            if i == tries - 1 or "422" in str(e) or "404" in str(e):
                raise
            time.sleep(20 * (i + 1) if "429" in str(e) else 3)


def rows(dataset, split, offset, length=100, config="default"):
    q = urllib.parse.urlencode(dict(dataset=dataset, config=config, split=split, offset=offset, length=length))
    try:
        return [r["row"] for r in get_json(f"{API}/rows?{q}")["rows"]]
    except Exception as e:  # noqa: BLE001
        print(f"  skip {dataset}@{offset}: {e}")
        return []


def filt(dataset, split, where, length, config="default"):
    q = urllib.parse.urlencode(dict(dataset=dataset, config=config, split=split, where=where, offset=0, length=length))
    return [r["row"] for r in get_json(f"{API}/filter?{q}")["rows"]]


def search(dataset, split, query, length=100, config="default"):
    q = urllib.parse.urlencode(dict(dataset=dataset, config=config, split=split, query=query, offset=0, length=length))
    for _ in range(6):
        d = get_json(f"{API}/search?{q}")
        if "rows" in d:
            return [r["row"] for r in d["rows"]]
        time.sleep(10)
    return []


def save(src: str, dest: Path) -> bool:
    if dest.exists():
        return True
    try:
        with urllib.request.urlopen(src, timeout=60) as r:
            img = Image.open(io.BytesIO(r.read())).convert("RGB")
        dest.parent.mkdir(parents=True, exist_ok=True)
        img.save(dest, quality=92)
        return True
    except Exception as e:  # noqa: BLE001
        print("  fail", dest.name, e)
        return False


def save_bytes(b: bytes, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    Image.open(io.BytesIO(b)).convert("RGB").save(dest, quality=95)


def sample_rows(dataset, split, n_total, picks, pred, length=100):
    """Scan random pages until `picks` rows satisfying pred are found."""
    out, pages = [], list(range(0, n_total, length))
    random.shuffle(pages)
    for off in pages:
        out += [r for r in rows(dataset, split, off, length) if pred(r)]
        if len(out) >= picks:
            break
    random.shuffle(out)
    return out[:picks]


# ------------------------------------------------------------------ categories
SUN = {  # sun397 label index -> category
    "beach": [46, 102, 204, 310, 254, 387],
    "nature": [244, 245, 159, 161, 383, 384, 385, 216, 368, 303, 305, 77, 185],
    "sky": [325],
    "plants": [57, 114, 163, 183, 175, 357],
    "city": [335, 326, 64, 121, 281, 3, 184],
    "landmark": [346, 347, 262, 263, 82, 85, 358, 237, 308, 242],
    "indoor": [227, 48, 213, 41, 133, 93, 186, 192],
    "party": [33, 31],
    "event": [333, 134, 332],
    "shopping": [101, 317, 338, 234, 233, 319, 173, 44, 45],
    "sports": [177, 360, 379, 349, 324],
}
COCO = dict(person=0, animals=[14, 17, 18, 19, 20, 21, 22, 23], vehicles=[2, 3, 4, 5, 6, 8, 1],
            sports=[30, 31, 32, 34, 36, 37, 38], cake=55)


def coco_role(r):
    o = r["objects"]
    W = r["width"] * r["height"]
    cats, areas = o["category"], o["area"]
    persons = [a for c, a in zip(cats, areas) if c == 0]
    big = lambda ids, frac: any(c in ids and a / W > frac for c, a in zip(cats, areas))  # noqa: E731
    if len(persons) == 1 and persons[0] / W > 0.18 and len(cats) <= 4:
        return "portrait"
    if len([a for a in persons if a / W > 0.02]) >= 4 and not big(COCO["sports"], 0.0):
        return "group"
    if not persons and big(COCO["animals"], 0.10):
        return "animals"
    if big(COCO["vehicles"], 0.20) and sum(a for a in persons) / W < 0.05:
        return "vehicles"
    if persons and big(COCO["sports"], 0.0) and max(persons) / W > 0.05:
        return "sports"
    return None


class Shard:
    """Random-access reader for one parquet shard over HTTP range requests:
    only the requested columns / row groups are transferred."""

    def __init__(self, dataset: str, split: str, idx: int = 0):
        import fsspec
        import pyarrow.parquet as pq

        url = f"https://huggingface.co/api/datasets/{dataset}/parquet/default/{split}/{idx}.parquet"
        self.f = fsspec.filesystem("http").open(url, block_size=4 << 20)
        self.pf = pq.ParquetFile(self.f)
        self.name = f"{dataset}/{split}/{idx}"

    def column(self, cols):
        return self.pf.read(columns=cols).to_pylist()

    def images(self, row_ids, col="image"):
        """Return {row_id: jpeg/png bytes} reading only the row groups needed."""
        out, base = {}, 0
        want = set(row_ids)
        for g in range(self.pf.num_row_groups):
            n = self.pf.metadata.row_group(g).num_rows
            hit = [r for r in want if base <= r < base + n]
            if hit:
                t = self.pf.read_row_group(g, columns=[col]).column(col).to_pylist()
                for r in hit:
                    v = t[r - base]
                    out[r] = v["bytes"] if isinstance(v, dict) else v
            base += n
        return out


def fetch_cats():
    jobs = []  # (category, name, bytes)

    def take(cat, src, shard, row_ids, col="image"):
        imgs = shard.images(row_ids, col)
        for i, r in enumerate(row_ids):
            if imgs.get(r):
                jobs.append((cat, f"{src}_{i:03d}", imgs[r]))
        print(f"  {cat:<10} +{len(row_ids):>3} from {shard.name}")

    # SUN397 scenes
    sun_label = {i: c for c, ids in SUN.items() for i in ids}
    want = {c: (PER_CAT // 2 if c in ("sports", "party", "event") else PER_CAT) for c in SUN}
    picked = {c: [0] * len(list((OUT / "cats" / c).glob("sun*"))) if (OUT / "cats" / c).exists() else [] for c in SUN}
    for idx in range(18):
        sh = Shard("tanganke/sun397", "test", idx)
        rows_ = sh.column(["label"])
        got = {c: [] for c in SUN}
        for i, r in enumerate(rows_):
            c = sun_label.get(r["label"])
            if c and len(picked[c]) + len(got[c]) < want[c]:
                got[c].append(i)
        for c, ids in got.items():
            if ids:
                take(c, f"sun{idx}", sh, ids)
                picked[c] += ids
        if all(len(picked[c]) >= want[c] for c in SUN):
            break

    # COCO people / animals / vehicles / sports
    sh = Shard("detection-datasets/coco", "val", 0)
    meta = sh.column(["objects", "width", "height"])
    roles = {}
    for i, r in enumerate(meta):
        role = coco_role(r)
        if role:
            roles.setdefault(role, []).append(i)
    for role, ids in roles.items():
        random.shuffle(ids)
        take(role, "coco", sh, sorted(ids[: PER_CAT if role != "sports" else PER_CAT // 2]))

    def rand_rows(ds, split, n, cat, src):
        sh = Shard(ds, split, 0)
        total = sh.pf.metadata.num_rows
        take(cat, src, sh, sorted(random.sample(range(total), n)))

    rand_rows("ethz/food101", "validation", PER_CAT, "food", "food101")
    rand_rows("timm/oxford-iiit-pet", "test", PER_CAT, "pets", "pets")
    rand_rows("naver-clova-ix/cord-v2", "test", PER_CAT // 2, "document", "cord")
    rand_rows("huggan/wikiart", "train", PER_CAT // 3, "graphics", "wikiart")

    # wave-ui: consecutive rows share a screenshot, so sample far-apart rows
    sh = Shard("agentsea/wave-ui", "test", 0)
    total = sh.pf.metadata.num_rows
    take("screenshot", "waveui", sh, sorted(random.sample(range(0, total, 40), PER_CAT)))

    # CC3M web photos found by caption for concepts the other sets lack
    sh = Shard("pixparse/cc3m-wds", "validation", 0)
    caps = [r["txt"].lower() for r in sh.column(["txt"])]
    for cat, words, n in [
        ("kids", ["baby", "toddler"], PER_CAT), ("party", ["wedding", "birthday"], PER_CAT // 2),
        ("event", ["concert", "fireworks"], PER_CAT // 2), ("graphics", ["cartoon", "vector illustration"], PER_CAT // 2),
        ("sky", ["sunset"], PER_CAT // 2), ("document", ["document", "letter"], PER_CAT // 2),
    ]:
        ids = [i for i, c in enumerate(caps) if any(f" {w}" in f" {c}" for w in words)]
        random.shuffle(ids)
        take(cat, "cc3m", sh, sorted(ids[:n]), col="jpg")

    print(f"writing {len(jobs)} images ...")
    for cat, name, b in jobs:
        dest = OUT / "cats" / cat / f"{name}.jpg"
        if not dest.exists():
            try:
                save_bytes(b, dest)
            except Exception as e:  # noqa: BLE001
                print("  bad image", name, e)


# ------------------------------------------------------------------- faces
def fetch_faces(n_people=60, max_per=8):
    """LFW people with >= 4 images (identity from filename), plus singletons as distractors."""
    import pyarrow.parquet as pq

    pqf = OUT / "lfw.parquet"
    if not pqf.exists():
        OUT.mkdir(parents=True, exist_ok=True)
        urllib.request.urlretrieve("https://huggingface.co/api/datasets/bitmind/lfw/parquet/default/train/0.parquet", pqf)
    t = pq.read_table(pqf).to_pylist()
    allr = [{"filename": r["filename"], "bytes": r["image"]["bytes"]} for r in t]
    by = {}
    for r in allr:
        by.setdefault(r["filename"].rsplit("_", 1)[0], []).append(r)
    multi = [p for p, v in by.items() if len(v) >= 4]
    single = [p for p, v in by.items() if len(v) == 1]
    random.shuffle(multi)
    random.shuffle(single)
    jobs = []
    for p in multi[:n_people]:
        for r in by[p][:max_per]:
            jobs.append((p, r))
    for p in single[:80]:
        jobs.append((p, by[p][0]))
    print(f"downloading {len(jobs)} LFW faces ({n_people} identities + 80 distractors)")
    with ThreadPoolExecutor(12) as ex:
        list(ex.map(lambda j: save_bytes(j[1]["bytes"], OUT / "faces" / j[0] / Path(j[1]["filename"]).with_suffix(".jpg").name), jobs))


if __name__ == "__main__":
    what = sys.argv[1:] or ["cats", "faces"]
    if "cats" in what:
        fetch_cats()
    if "faces" in what:
        fetch_faces()
