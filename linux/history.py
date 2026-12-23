#!/usr/bin/env python3
"""Pages visited in Chrome, best first, as one JSON object on standard output.

The history file is only read, on this computer, and nothing is sent anywhere.
{"sites": [[host, address, title, score]], "pages": [[address, title, score, plain words]]}
"""
import json, os, pathlib, re, sqlite3, sys, time, unicodedata
from urllib.parse import urlsplit

def plain(text):
    return "".join(c for c in unicodedata.normalize("NFD", text.lower()) if not unicodedata.combining(c))

def newest():
    given = os.environ.get("VANTA_CHROME_HISTORY")
    if given: return pathlib.Path(given)
    base = pathlib.Path(os.environ.get("XDG_CONFIG_HOME") or pathlib.Path.home() / ".config") / "google-chrome"
    return max(base.glob("*/History"), key=lambda f: f.stat().st_mtime, default=None)

def read(file):
    # Chrome keeps the file locked while it runs: "immutable" reads it as it is on disk.
    base = sqlite3.connect(f"{file.absolute().as_uri()}?immutable=1", uri=True)
    try:
        return base.execute("select url, title, visit_count, typed_count, last_visit_time from urls where hidden = 0 and url like 'http%' order by last_visit_time desc limit 8000").fetchall()
    finally: base.close()

def rank(rows, now):
    pages, sites = [], {}
    for url, title, visits, typed, last in rows:
        try: at = urlsplit(url); host = at.hostname or ""
        except ValueError: continue
        if not host or len(url) > 400 or re.search(r"(^|\.)google\.[a-z.]+$", host) and at.path in ("/search", "/url", "/sorry/index"): continue
        # Chrome counts microseconds from 1601.
        days = max(0, now - (last / 1e6 - 11644473600)) / 86400
        score = (visits + 4 * typed) * (1 if days < 4 else .7 if days < 15 else .4 if days < 90 else .2)
        name = host.removeprefix("www.")
        site = sites.setdefault(name, [f"{at.scheme}://{at.netloc}/", "", 0, 0])
        site[2] += score
        if (title or "") and score >= site[3] or at.path in ("", "/") and title: site[1], site[3] = title, 1e9 if at.path in ("", "/") else score
        if len(at.query) < 160: pages.append([url, title or "", round(score, 1), plain((title or "") + " " + name + at.path)])
    pages.sort(key=lambda p: -p[2])
    return {"sites": sorted(([n, s[0], s[1], round(s[2], 1)] for n, s in sites.items()), key=lambda s: -s[3])[:1500], "pages": pages[:3000]}

if __name__ == "__main__":
    try:
        file = newest()
        found = rank(read(file), time.time()) if file else {"sites": [], "pages": []}
    except (OSError, sqlite3.Error): found = {"sites": [], "pages": []}
    json.dump(found, sys.stdout, ensure_ascii=False, separators=(",", ":"))
