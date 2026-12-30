# What the planner reads of the teapot

The planner page ("Чайник") fills itself from the game's traffic. Messages are recognised by their make-up and by
the ids in them (`src/home_decode.rs`), not by command ids, which change with every version. The command ids
below are the ones seen in the captures of game version 7.x, for reference only.

| What | When it comes | Make-up (header fields 3 and 6 left out) | Seen as |
|---|---|---|---|
| Learned furnishing blueprints | login; one id when learned in the open world | `7: packed furnishing ids`, `8` | 6586 |
| Learned set blueprints | login | `1: packed set ids`, `5: 1` | 23840 |
| Gifts claimed | login | `7: packed gift event ids` | 1472 |
| A gift claimed now | on claiming | `2: character`, `12: gift event` | 9205 |
| Placed furnishings | login and entering the realm | repeated `5: {1: furnishing, 2: count}` | 5489 |
| A saved area | on saving in the editor | `2: {14, 15: {9: repeated {1: furnishing, 8: guid}}}` | 26204 |
| Purchase at the Realm Depot | on buying | `6: {4: {9: {1: item, 2: count}}, 9: times}`, `11: 1048` | 901 |
| Item used from the bag | on learning | `4: item guid`, `12: count` | 6682 |
| Answer to it | on learning in the open world | `8: blueprint item`, `13: guid` | 3243 |

## Currency and crafting queue

| What | When it comes | Make-up | Seen as |
|---|---|---|---|
| Realm Currency on hand | login and whenever it changes | player property `10042` | 28404 |
| Craft started | client request | `1: avatar`, `11: recipe id` | 9652 |
| Finished craft taken | client request | `2: recipe id` | 29585 |
| Craft finished with a vial | client request | `5: {2: count, 7: recipe id}` | 4726 |

The three craft requests are too plain to recognise by their make-up, so they are matched by command id, and the
numbers must be updated for a new game version. Recipe ids, furnishings and times are `makes` in
`src/data/furnishing_data.json`. At Trust Rank 10 every craft takes 4 hours less.

Not captured yet, so not read: the server's queue list (items queued before capture, speedups from friends), Realm
Bounty, adeptal energy and the unclaimed jar (the jar is taken from HoYoLAB).

## Limits

- Inside the realm the game sends no list when a blueprint is learned. It is known from the purchase at the depot,
  or from the use of a blueprint that was already in the bag. A set or blueprint got any other way inside the realm
  (a reward, for example) shows up at the next login.
- Furnishings crafted inside the realm are not counted until the next login.
- Whether the bag count includes placed furnishings is not known, so the larger of the two is taken.

## Finding something that stopped being read

Turn on Settings -> Power Tools -> "Traffic Probe" before logging in: the first 150 seconds of a session are kept
as hex in `probe-raw-<date>.log`. Compare the message with the table above.
