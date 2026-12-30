# Teapot data discovery (what the traffic says about blueprints, sets, shop and gifts)

The planner page ("Чайник") reads the furnishings in the bag from the game's traffic. It does **not** yet read
which blueprints and sets are learned, which furnishings are placed, the crafting queue, or which gifts were
collected: those messages have not been identified, so they are marked by hand on the page. This is how to find
them with the probe (`src/probe.rs`). It writes a line for every message in a window that carries a long list
(12 or more) of ids, which is what a list of learned blueprints or sets should look like.

## How the probe works (so the marks are useful)

- Turn it on in Settings -> Power Tools -> "Traffic Probe", then type a label in the box below it and click "Mark".
- A mark opens a **40 second window**: rare messages are written in full and lists of ids are logged. A new mark
  replaces the window, so write the mark first, then do exactly one thing, then wait for the game to finish it.
- When a game session starts the probe keeps the first **150 seconds** of traffic as raw hex, and lists of ids are
  logged in that window too. That is where the full lists (everything already learned) should appear.
- Spend nothing else in the same window: a purchase and a craft at the same time cannot be told apart.

## Steps

1. Mark "about to log in". Log in and wait about 3 minutes without opening the realm.
2. Mark "enter realm". Enter the realm. Note whether a new handshake appears.
3. Mark "open depot". Open Tubby's Realm Depot and its tabs (Realm Treasures, Furnishings, Blueprints).
4. Mark "bought Vial of Adeptal Speed". Buy one (10 Realm Currency).
5. Mark "bought blueprint <name>". Buy one blueprint with a known price; write the price in the mark.
6. Mark "bought set blueprint <name>". Same for a set.
7. Mark "bought furnishing <name>". Buy one finished item (an item sold directly, not a blueprint), with its price.
8. Mark "learn blueprint <name>" / "learn set <name>", if learning is a separate step in the game after buying.
9. Mark "craft <name>". Start crafting a furnishing you already know. Write the counts before.
10. Mark "vial on <name>". Use a Vial of Adeptal Speed to finish it. Write the counts after.
11. Mark "opened editor", then "place <name>", then "remove <name>" (one mark each).
12. Mark "set info viewed", "set placed", "collect gift <character>", "set removed" (one mark each).
13. Mark "logging out". Log out. Mark "logging in again". Log in, and wait 3 minutes.

Keep a note of the counts you see in the game at each step (Realm Currency, pieces owned, learned blueprints), since
the log has only numbers.

## What to look for in `probe-<date>.log`

- `lists=[ids at ...: N numbers from A to B]`: a list of ids. One whose length grows by one after step 8 is
  the learned blueprints; the same for sets. Compare A..B with `item_id` and `sets[].id` in
  `src/data/furnishing_data.json`.
- Lines inside the window of step 4-7: the shop (what is on sale, prices, how many left today or in total) and the
  Realm Currency change. A price that does not match the wiki would be seen here.
- Lines inside the window of step 9-10: the crafting queue and the finished furnishing.
- Lines inside the window of step 12 "collect gift": the gift reward, and which character/set it was for.
- `probe-raw-<date>.log` has the same messages as hex, for reading the exact layout.

When the layout is known, add a `matches_*` function in `vendor/auto-artifactarium/src/unk_util.rs` (match by
content, like `find_best_field`), keep the result in `PlayerData` and the profile, and set the matching flag in
`home::Decoded` so the page stops asking for manual marks.
