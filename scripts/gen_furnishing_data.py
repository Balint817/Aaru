"""Builds src/data/furnishing_data.json for the Serenitea Pot ("teapot") planner from the game's own tables.

Source: DimbreathBot/AnimeGameData on GitHub.
  FurnitureSuiteExcelConfigData + BinOutput/HomeworldFurnitureSuit  -> sets and their pieces
  HomeWorldEventExcelConfigData                                     -> who likes each set, and the gift's id
  MaterialExcelConfigData                                           -> which blueprint item unlocks what
  ShopGoodsExcelConfigData (shop 1048, the Realm Depot)             -> current Realm Currency prices
  HomeWorldFurnitureExcelConfigData, FurnitureMakeExcelConfigData   -> names, sources, what can be crafted

Run from the root of the project:  python scripts/gen_furnishing_data.py
Set AGD_DIR to a local clone to read from disk instead of downloading.
"""
import json
import os
import time
import urllib.request

BASE = "https://raw.githubusercontent.com/DimbreathBot/AnimeGameData/HEAD/"
OUT = "src/data/furnishing_data.json"
REALM_DEPOT = 1048
REALM_CURRENCY = 204

# Some piece lists are published under a number instead of the set's file name. Matched by their contents
# against the sets' listed furnishings (genshinimpact.th.gl/db/furnishing-sets/furnset_<id>).
UNNAMED_LAYOUTS = {
    112: "5504518725234707616", 113: "13930448539121595600", 114: "5760417629338242409",
    115: "1779326353880907309", 116: "7239658446326292371", 117: "17554007633746898451",
    118: "18079563576172398829", 119: "2835480212959382459", 120: "15940049179372336469",
}


def load(path):
    local = os.environ.get("AGD_DIR")
    if local:
        with open(os.path.join(local, path), encoding="utf-8") as f:
            return json.load(f)
    for attempt in range(4):
        try:
            request = urllib.request.Request(BASE + path, headers={"User-Agent": "aaru-furnishing-data"})
            return json.load(urllib.request.urlopen(request, timeout=120))
        except Exception:  # noqa: BLE001
            if attempt == 3:
                raise
            time.sleep(1 + attempt)


def table(name):
    return load(f"ExcelBinOutput/{name}.json")


def depot_prices(goods, now):
    """item id -> {price, limit, daily}: what the Realm Depot asks now."""
    best = {}
    for g in goods:
        if g.get("shopType") != REALM_DEPOT or not g.get("beginTime", "") <= now <= g.get("endTime", "9999"):
            continue
        costs = [c for c in g.get("costItems", []) if c.get("id")]
        if len(costs) != 1 or costs[0]["id"] != REALM_CURRENCY or g.get("itemCount", 1) != 1:
            continue
        old = best.get(g["itemId"])
        if old is None or g["beginTime"] >= old[0]:
            best[g["itemId"]] = (g["beginTime"], {
                "price": costs[0]["count"], "limit": g.get("buyLimit") or None,
                "daily": g.get("refreshType") == "SHOP_REFRESH_DAILY",
            })
    return {k: v[1] for k, v in best.items()}


def build(tables, suite_units, now):
    text = tables["text"]

    def name_of(row, field="nameTextMapHash"):
        return text.get(str(row.get(field)), "")

    furniture = {f["id"]: f for f in tables["furniture"]}
    craftable = {m["furnitureItemID"] for m in tables["make"]}
    avatars = {a["id"]: name_of(a) for a in tables["avatars"]}
    prices = depot_prices(tables["goods"], now)

    blueprint_of, set_blueprint_of = {}, {}
    for material in tables["materials"]:
        for use in material.get("itemUse", []):
            op, params = use.get("useOp"), use.get("useParam") or [""]
            if op == "ITEM_USE_UNLOCK_FURNITURE_FORMULA":
                blueprint_of[int(params[0])] = material["id"]
            elif op == "ITEM_USE_UNLOCK_FURNITURE_SUITE":
                set_blueprint_of[int(params[0])] = material["id"]

    def shop(item):
        return None if item not in prices else {"item_id": item, **prices[item]}

    likes = {}
    for e in tables["events"]:
        # ids below 1000 are unused test entries
        if e.get("eventType") == "HOME_AVATAR_REWARD_EVENT" and e["eventID"] >= 1000:
            likes.setdefault(e["furnitureSuitID"], []).append(
                {"id": e["avatarID"], "name": avatars.get(e["avatarID"], str(e["avatarID"])), "event": e["eventID"]})

    sets, needed, problems = [], set(), []
    for suite in tables["suites"]:
        sid = suite["suiteID"]
        units = suite_units.get(sid)
        name = name_of(suite, "suiteNameTextMapHash")
        if not units:
            if sid in likes:
                problems.append(f"no pieces known for gift set {sid} {name}")
            continue
        counts = {}
        for unit in units:
            counts[unit] = counts.get(unit, 0) + 1
        needed.update(counts)
        blueprint = set_blueprint_of.get(sid)
        sets.append({
            "id": sid, "name": name, "blueprint_item": blueprint, "shop": shop(blueprint),
            "characters": sorted(likes.get(sid, []), key=lambda c: c["event"]),
            "components": [{"id": k, "qty": v} for k, v in sorted(counts.items())],
        })
        if suite.get("itemIcon"):
            sets[-1]["icon"] = suite["itemIcon"]

    furnishings = []
    # Every furnishing is listed, so that the program can recognise any of them in the game's traffic.
    for fid, row in sorted(furniture.items()):
        entry = {"id": fid, "craftable": fid in craftable}
        if fid in blueprint_of:
            entry["blueprint_item"] = blueprint_of[fid]
        if fid in craftable or fid in needed:
            entry["name"] = name_of(row) or str(fid)
            if row.get("itemIcon") or row.get("icon"):
                entry["icon"] = row.get("itemIcon") or row.get("icon")
        if fid in needed:
            blueprint = shop(blueprint_of.get(fid))
            if blueprint:
                entry["blueprint"] = blueprint
            direct = shop(fid)
            if direct:
                entry["direct"] = direct
            sources = [text.get(str(h)) for h in row.get("sourceTextList", [])]
            entry["source"] = [s for s in sources if s]
        furnishings.append(entry)
    return sets, furnishings, problems


def main():
    print("reading the game tables ...")
    tables = {
        "suites": table("FurnitureSuiteExcelConfigData"),
        "events": table("HomeWorldEventExcelConfigData"),
        "materials": table("MaterialExcelConfigData"),
        "goods": table("ShopGoodsExcelConfigData"),
        "furniture": table("HomeWorldFurnitureExcelConfigData"),
        "make": table("FurnitureMakeExcelConfigData"),
        "avatars": table("AvatarExcelConfigData"),
        "text": {**load("TextMap/TextMapEN.json"), **load("TextMap/TextMap_MediumEN.json")},
    }
    units = {}
    for suite in tables["suites"]:
        for stem in (suite.get("jsonName"), UNNAMED_LAYOUTS.get(suite["suiteID"])):
            try:
                layout = load(f"BinOutput/HomeworldFurnitureSuit/{stem}.json") if stem else None
            except Exception:  # noqa: BLE001
                layout = None
            if layout:
                break
        if not layout:
            continue
        units[suite["suiteID"]] = [u["furnitureID"] for u in layout.get("furnitureUnits", [])]

    sets, furnishings, problems = build(tables, units, time.strftime("%Y-%m-%d %H:%M:%S"))
    gift_sets = [s for s in sets if s["characters"]]
    if len(gift_sets) < 50:
        raise SystemExit(f"only {len(gift_sets)} gift sets read: the tables changed, nothing written")
    data = {"generated": time.strftime("%Y-%m-%d"), "source": "DimbreathBot/AnimeGameData",
            "sets": sets, "furnishings": furnishings,
            # [recipe id, furnishing id, seconds], for the crafting queue.
            "makes": [[m["configID"], m["furnitureItemID"], m["makeTime"]] for m in tables["make"]]}
    with open(OUT, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, separators=(",", ":"))
    print(f"wrote {OUT}: {len(sets)} sets ({len(gift_sets)} with gifts), "
          f"{sum(len(s['characters']) for s in sets)} gifts, {len(furnishings)} furnishings")
    for problem in problems:
        print("  !", problem)


if __name__ == "__main__":
    main()
