"""Offline check of the parsing in gen_furnishing_data.py against HTML shaped like the wiki's output.
The HTML below is hand-made from what the pages show; it proves the parser logic, not the live layout:
run gen_furnishing_data.py itself to see the wiki's own counts checked."""
import sys, os
sys.path.insert(0, os.path.dirname(__file__))
import gen_furnishing_data as g

SETS = """<table class="wikitable"><tr><th>Name</th><th>Components</th><th>Characters</th></tr>
<tr><td>Garb for Glorious Gourmet</td><td><a title="x">"Chill Afternoon Tea Time"</a> \u00d72 <a title="y">Restaurant Rug: "Bathing in the Breeze"</a> \u00d74</td>
<td><a title="Furina">Furina</a><br><a title="Raiden Shogun">Raiden</a><br><a title="Yun Jin">Yun Jin</a></td></tr></table>
<table><tr><td>Gift Set</td></tr><tr><td>Exterior</td><td><a title="Glittering Street">Glittering Street</a></td></tr>
<tr><td>Interior</td><td><a title="Garb for Glorious Gourmet">Garb</a></td></tr></table>"""
BP = """<h2>Adeptal Mirror<span class="mw-editsection">[edit]</span></h2><p>There are <b>2</b> Adeptal Mirror Blueprints:</p>
<table><tr><th>Item</th><th>Adeptal Mirror Round</th></tr><tr><td>Blueprint: Tea Talk</td><td>1</td></tr><tr><td>Blueprint: Busy Kitchen</td><td>3</td></tr></table>
<h2>Remarkable Chests</h2><p>There are 2 Furnishing Blueprints:</p><ul><li>Blueprint: "Chill Afternoon Tea Time"</li><li>Blueprint: Other</li></ul>
<h2>Teyvat Vendors</h2><h3>Goth</h3><table><tr><th>Item</th><th>Cost</th></tr><tr><td>Blueprint: Adventurer Camp</td><td>50,000</td></tr></table>
<h2>Events</h2><table><tr><th>Item</th><th>Event</th></tr><tr><td>Blueprint: "Cider Lakelight"</td><td>Alchemical Ascension</td></tr></table>
<h2>Tubby - Realm Depot</h2><p>There are 2 blueprints available from the Realm Depot:</p><ul><li>Blueprint: Garb for Glorious Gourmet</li><li>Blueprint: Restaurant Rug: "Bathing in the Breeze"</li></ul>"""
DEPOT = """<h2>Furnishing Blueprints</h2><table><tr><th>Item</th><th>Cost</th><th>Stock</th><th>TotalCost</th></tr>
<tr><td>Blueprint: Garb for Glorious Gourmet</td><td>240<span>(180)</span></td><td>1</td><td>240(180)</td></tr>
<tr><td>Blueprint: Restaurant Rug: "Bathing in the Breeze"</td><td>160</td><td>1</td><td>160</td></tr></table>
<h2>Riches of the Realm</h2><table><tr><th>Item</th><th>Cost</th><th>Stock</th><th>TotalCost</th></tr><tr><td>Sub-Space Waypoint</td><td>100</td><td>10</td><td>1,000</td></tr></table>"""

sets = g.parse_sets(g.read(SETS))
assert sets[0]["name"] == "Garb for Glorious Gourmet"
assert sets[0]["components"] == [{"name": '"Chill Afternoon Tea Time"', "qty": 2}, {"name": 'Restaurant Rug: "Bathing in the Breeze"', "qty": 4}], sets[0]["components"]
assert sets[0]["characters"] == ["Furina", "Raiden Shogun", "Yun Jin"]
places = g.parse_places(g.read(SETS)); assert places == {"glittering street": "outdoor", "garb for glorious gourmet": "indoor"}, places
src, stated, seen = g.parse_sources(g.read(BP))
assert src[g.norm("Tea Talk")]["special"] == [{"kind": "Adeptal Mirror", "detail": "Round 1"}]
assert src[g.norm("Adventurer Camp")]["special"][0] == {"kind": "Vendor", "detail": "Goth: 50,000"}, src[g.norm("Adventurer Camp")]
assert src[g.norm('"Chill Afternoon Tea Time"')]["chest"] and src[g.norm("Garb for Glorious Gourmet")]["depot"]
assert stated == {"Adeptal Mirror": 2, "Remarkable Chests": 2, "Tubby - Realm Depot": 2}, stated
assert seen["Adeptal Mirror"] == 2 and seen["Remarkable Chests"] == 2 and seen["Tubby - Realm Depot"] == 2, seen
bp, items = g.parse_depot(g.read(DEPOT))
assert bp[g.norm("Garb for Glorious Gourmet")] == {"list": 240, "discounted": 180, "stock": 1}, bp
assert bp[g.norm('Restaurant Rug: "Bathing in the Breeze"')] == {"list": 160, "discounted": None, "stock": 1}
assert items == {"sub space waypoint": {"list": 100, "discounted": None, "stock": 10}}, items
assert g.norm("Maison Cardinalice\u2019s Cabinet") == g.norm("Maison Cardinalice's Cabinet")
print("gen_furnishing_data parser: all checks passed")
