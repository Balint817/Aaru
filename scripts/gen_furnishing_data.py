"""Builds src/data/furnishing_data.json: furnishing sets, what each needs, who likes it, and how every
furnishing blueprint can be got (and what it costs), for the Serenitea Pot ("teapot") planner.

Sources (all fetched live; nothing is guessed offline):
  - Genshin Impact Wiki (Fandom), through the MediaWiki API:
      Furnishing_Set          -> sets: components with counts, characters who like them
      Furnishing_Blueprint    -> where each blueprint comes from (Realm Depot / chests / Adeptal Mirror / Trust Rank /
                                 vendors / quests / events / Battle Pass)
      Serenitea_Pot/Realm_Depot -> Realm Currency price of each blueprint (list price and discounted price)
  - Project Amber (gi.yatta.moe, already used by the other scripts): item ids of furnishings and sets, so the
    "pieces owned" the game reports can be matched to a furnishing by id.

Run from the root of the project:  python scripts/gen_furnishing_data.py
It prints a check against the counts the wiki itself states ("There are 352 Furnishing Blueprints") and the
matches it could not make; read that before committing the file.
"""
import json
import re
import sys
import time
import urllib.parse
import urllib.request
from html.parser import HTMLParser

WIKI = "https://genshin-impact.fandom.com/api.php"
AMBER = "https://gi.yatta.moe/api/v2/"
OUT = "src/data/furnishing_data.json"
UA = {"User-Agent": "Mozilla/5.0 aaru-furnishing-data"}


def norm(name):
    """The key of a name; the same as normName() in ui/home_planner.js."""
    s = (name or "").lower()
    s = re.sub("[\u2018\u2019\u201b`]", "'", s)
    s = re.sub("[\u201c\u201d]", '"', s)
    return re.sub(r"[^a-z0-9]+", " ", s).strip()


def get_json(url):
    for attempt in range(4):
        try:
            request = urllib.request.Request(url, headers=UA)
            return json.load(urllib.request.urlopen(request, timeout=60))
        except Exception as e:  # noqa: BLE001
            last = e
            time.sleep(1 + attempt)
    print(f"  ! could not fetch {url}: {last}", file=sys.stderr)
    return None


def wiki_html(page):
    query = urllib.parse.urlencode({
        "action": "parse", "page": page, "prop": "text", "format": "json",
        "formatversion": "2", "redirects": "1",
    })
    data = get_json(f"{WIKI}?{query}")
    if not data or "parse" not in data:
        raise SystemExit(f"the wiki gave no page for {page}")
    return data["parse"]["text"]


# ---------------------------------------------------------------------------
# A small reader for the HTML the wiki returns: headings, paragraphs, list items and tables
# (each cell with its text and the titles of the links in it).

VOID = {"br", "img", "hr", "input", "meta", "link", "wbr", "col"}


def clean(text):
    text = text.replace("\xa0", " ")
    text = re.sub(r"\[\s*(edit|edit source)[^\]]*\]", "", text)
    return re.sub(r"\s+", " ", text).strip()


class Doc(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.blocks = []        # ("h", level, text) ("p", text) ("li", text, links) ("table", rows)
        self.stack = []         # (tag, skipped)
        self.skip = 0
        self.tables = []        # open tables: {"rows": [], "row": None, "cell": None}
        self.heading = None
        self.para = None
        self.items = []         # open list items outside tables

    def _target(self):
        if self.tables and self.tables[-1]["cell"] is not None:
            return self.tables[-1]["cell"]
        if self.items:
            return self.items[-1]
        return None

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        classes = (a.get("class") or "").split()
        skipped = tag in ("script", "style") or "mw-editsection" in classes or tag == "sup"
        if tag not in VOID:
            self.stack.append((tag, skipped))
            if skipped:
                self.skip += 1
        if self.skip:
            return
        if tag == "br":
            target = self._target()
            if target is not None:
                target["text"].append(" ")
        elif tag in ("h1", "h2", "h3", "h4"):
            self.heading = {"level": int(tag[1]), "text": []}
        elif tag == "p":
            self.para = []
        elif tag == "table":
            self.tables.append({"rows": [], "row": None, "cell": None})
        elif tag == "tr" and self.tables:
            self.tables[-1]["row"] = []
        elif tag in ("td", "th") and self.tables:
            self.tables[-1]["cell"] = {"text": [], "links": []}
        elif tag == "li" and not self.tables:
            self.items.append({"text": [], "links": []})
        elif tag == "a":
            title = a.get("title")
            target = self._target()
            if title and target is not None and not title.startswith(("File:", "Category:")):
                if title not in target["links"]:
                    target["links"].append(title)

    def handle_endtag(self, tag):
        if tag in VOID:
            return
        # close up to the matching tag
        for i in range(len(self.stack) - 1, -1, -1):
            if self.stack[i][0] == tag:
                for _, skipped in self.stack[i:]:
                    if skipped:
                        self.skip -= 1
                del self.stack[i:]
                break
        else:
            return
        if self.skip:
            return
        if tag in ("h1", "h2", "h3", "h4") and self.heading:
            self.blocks.append(("h", self.heading["level"], clean("".join(self.heading["text"]))))
            self.heading = None
        elif tag == "p" and self.para is not None:
            self.blocks.append(("p", clean("".join(self.para))))
            self.para = None
        elif tag in ("td", "th") and self.tables and self.tables[-1]["cell"] is not None:
            table = self.tables[-1]
            cell = table["cell"]
            cell["text"] = clean("".join(cell["text"]))
            if table["row"] is not None:
                table["row"].append(cell)
            table["cell"] = None
        elif tag == "tr" and self.tables and self.tables[-1]["row"] is not None:
            table = self.tables[-1]
            if table["row"]:
                table["rows"].append(table["row"])
            table["row"] = None
        elif tag == "table" and self.tables:
            table = self.tables.pop()
            if table["rows"]:
                self.blocks.append(("table", table["rows"]))
        elif tag == "li" and self.items:
            item = self.items.pop()
            self.blocks.append(("li", clean("".join(item["text"])), item["links"]))

    def handle_data(self, data):
        if self.skip:
            return
        if self.heading is not None:
            self.heading["text"].append(data)
        if self.para is not None:
            self.para.append(data)
        target = self._target()
        if target is not None:
            target["text"].append(data)


def read(html):
    doc = Doc()
    doc.feed(html)
    return doc.blocks


# ---------------------------------------------------------------------------
# Sets

def parse_sets(blocks):
    sets = []
    for block in blocks:
        if block[0] != "table":
            continue
        rows = block[1]
        header = [c["text"].lower() for c in rows[0]]
        if not ("name" in header and "components" in header and "characters" in header):
            continue
        ci, ni, hi = header.index("components"), header.index("name"), header.index("characters")
        for row in rows[1:]:
            if len(row) <= max(ci, ni, hi):
                continue
            name = row[ni]["text"]
            comps = [
                {"name": clean(m.group(1)), "qty": int(m.group(2))}
                for m in re.finditer(r"(.+?)\s*\u00d7\s*(\d+)", row[ci]["text"])
            ]
            chars = row[hi]["links"] or row[hi]["text"].split()
            if name and comps:
                sets.append({"name": name, "characters": chars, "components": comps})
    return sets


def parse_places(blocks):
    """Exterior / Interior of the gift sets, from the navigation box at the bottom of the page."""
    places, in_gift = {}, False
    for block in blocks:
        if block[0] != "table":
            continue
        for row in block[1]:
            texts = [c["text"] for c in row]
            if texts and texts[0] == "Gift Set":
                in_gift = True
            if in_gift and len(row) >= 2 and texts[0] in ("Exterior", "Interior"):
                for title in row[1]["links"]:
                    places[norm(title)] = "outdoor" if texts[0] == "Exterior" else "indoor"
    return places


# ---------------------------------------------------------------------------
# Blueprints

def strip_bp(name):
    return re.sub(r"^\s*Blueprint:\s*", "", name).strip()


def parse_sources(blocks):
    """key -> {"chest": bool, "depot": bool, "special": [{kind, detail}]} and the counts the wiki states."""
    entries, stated, seen = {}, {}, {}
    h2 = h3 = ""

    def entry(name):
        name = strip_bp(name)
        return entries.setdefault(norm(name), {"name": name, "chest": False, "depot": False, "special": []})

    def count(section, n=1):
        seen[section] = seen.get(section, 0) + n

    for block in blocks:
        kind = block[0]
        if kind == "h":
            if block[1] <= 2:
                h2, h3 = block[2], ""
            else:
                h3 = block[2]
            continue
        low = h2.lower()
        if kind == "p":
            m = re.search(r"There are\s+([\d,]+)\b", block[1])
            if m and h2:
                stated[h2] = int(m.group(1).replace(",", ""))
        elif kind == "li":
            text = block[1]
            if not text.lower().startswith("blueprint:"):
                continue
            if "remarkable chest" in low:
                entry(text)["chest"] = True
                count(h2)
            elif "realm depot" in low or "tubby" in low:
                entry(text)["depot"] = True
                count(h2)
            elif "battle pass" in low:
                entry(text)["special"].append({"kind": "Battle Pass", "detail": h2})
                count(h2)
        elif kind == "table":
            rows = block[1]
            for row in rows:
                if not row or not row[0]["text"].lower().startswith("blueprint:"):
                    continue
                rest = [c["text"] for c in row[1:]]
                tail = " ".join(t for t in rest if t)
                if "adeptal mirror" in low:
                    detail = f"Round {rest[0]}" if rest else ""
                    entry(row[0]["text"])["special"].append({"kind": "Adeptal Mirror", "detail": detail})
                elif "trust rank" in low:
                    entry(row[0]["text"])["special"].append({"kind": "Trust Rank", "detail": f"Rank {rest[0]}" if rest else ""})
                elif "vendor" in low:
                    detail = (h3 + ": " if h3 else "") + tail
                    entry(row[0]["text"])["special"].append({"kind": "Vendor", "detail": detail.strip()})
                elif "quest" in low:
                    entry(row[0]["text"])["special"].append({"kind": "Quest", "detail": tail})
                elif "event" in low:
                    entry(row[0]["text"])["special"].append({"kind": "Event", "detail": tail})
                elif "battle pass" in low:
                    entry(row[0]["text"])["special"].append({"kind": "Battle Pass", "detail": h2})
                else:
                    continue
                count(h2)
    return entries, stated, seen


def numbers(text):
    return [int(n.replace(",", "")) for n in re.findall(r"\d[\d,]*", text)]


def parse_depot(blocks):
    """name key -> {"list": n, "discounted": n|None} for blueprints, and the same for finished items."""
    blueprints, items = {}, {}
    heading = ""
    for block in blocks:
        if block[0] == "h":
            heading = block[2]
        elif block[0] == "table":
            rows = block[1]
            header = [c["text"].lower() for c in rows[0]]
            if not header or not header[0].startswith("item") or len(header) < 2 or "cost" not in header[1]:
                continue
            for row in rows[1:]:
                if len(row) < 2:
                    continue
                name, nums = row[0]["text"], numbers(row[1]["text"])
                if not nums:
                    continue
                price = {"list": nums[0], "discounted": nums[1] if len(nums) > 1 and nums[1] < nums[0] else None}
                stock = numbers(row[2]["text"]) if len(row) > 2 else []
                if stock:
                    price["stock"] = stock[0]
                if name.lower().startswith("blueprint:"):
                    blueprints[norm(strip_bp(name))] = price
                elif "riches" in heading.lower():
                    items[norm(name)] = price
    return blueprints, items


# ---------------------------------------------------------------------------
# Item ids (Project Amber)

def amber_ids(path):
    data = get_json(AMBER + path)
    if not data:
        return {}
    items = data.get("data", {}).get("items", data.get("data", {}))
    pairs = items.values() if isinstance(items, dict) else items
    out = {}
    for item in pairs:
        if isinstance(item, dict) and "id" in item and "name" in item:
            out[norm(strip_bp(str(item["name"])))] = int(item["id"])
    return out


# ---------------------------------------------------------------------------

def main():
    print("reading the wiki ...")
    set_blocks = read(wiki_html("Furnishing_Set"))
    bp_blocks = read(wiki_html("Furnishing_Blueprint"))
    depot_blocks = read(wiki_html("Serenitea_Pot/Realm_Depot"))

    sets = parse_sets(set_blocks)
    places = parse_places(set_blocks)
    sources, stated, seen = parse_sources(bp_blocks)
    depot_bp, depot_items = parse_depot(depot_blocks)
    if not sets or not sources or not depot_bp:
        raise SystemExit(f"nothing read: {len(sets)} sets, {len(sources)} blueprints, {len(depot_bp)} prices")

    print("reading item ids (Project Amber) ...")
    furniture_ids = amber_ids("en/furniture")
    suite_ids = amber_ids("en/furnitureSuite")

    needed = {}
    for s in sets:
        needed[norm(s["name"])] = s["name"]
        for c in s["components"]:
            needed[norm(c["name"])] = c["name"]

    furnishings, unknown, no_id = [], [], []
    for key, name in sorted(needed.items()):
        obtain = {}
        if key in depot_bp:
            obtain["depot"] = {k: v for k, v in depot_bp[key].items() if v is not None and k != "stock"}
        if key in depot_items:
            obtain["direct"] = {k: v for k, v in depot_items[key].items() if v is not None}
        src = sources.get(key)
        if src:
            if src["chest"]:
                obtain["chest"] = True
            if src["special"]:
                obtain["special"] = src["special"]
        if not obtain:
            unknown.append(name)
        item_id = furniture_ids.get(key)
        if item_id is None:
            no_id.append(name)
        furnishings.append({"key": key, "name": name, "item_id": item_id, "obtain": obtain})

    out_sets = []
    for s in sets:
        key = norm(s["name"])
        out_sets.append({
            "id": suite_ids.get(key), "name": s["name"], "place": places.get(key),
            "characters": s["characters"], "components": s["components"],
        })

    data = {
        "generated": time.strftime("%Y-%m-%d"),
        "source": {"sets": "Genshin Impact Wiki: Furnishing Set",
                   "blueprints": "Genshin Impact Wiki: Furnishing Blueprint, Serenitea Pot/Realm Depot",
                   "ids": "Project Amber"},
        "sets": out_sets,
        "furnishings": furnishings,
    }
    with open(OUT, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))

    print(f"\nwrote {OUT}: {len(out_sets)} sets, {len(furnishings)} furnishings/blueprints")
    print("\ncheck against the counts the wiki states (a difference means the page layout changed):")
    for section, n in stated.items():
        got = seen.get(section)
        if got is not None:
            print(f"  {'ok ' if got == n else 'DIFF'} {section}: wiki says {n}, read {got}")
    print(f"\nprices read: {len(depot_bp)} blueprints, {len(depot_items)} finished items")
    print(f"no way to get found for {len(unknown)} needed furnishings: {unknown[:15]}")
    print(f"no item id matched for {len(no_id)} needed furnishings: {no_id[:15]}")
    print(f"sets without a place: {sum(1 for s in out_sets if not s['place'])}; without an id: {sum(1 for s in out_sets if not s['id'])}")


if __name__ == "__main__":
    main()
