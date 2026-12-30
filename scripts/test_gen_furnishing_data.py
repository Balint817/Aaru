import gen_furnishing_data as g

tables = {
    "text": {"1": "Set", "2": "Chair", "3": "Amber", "4": "Sold in the Depot"},
    "suites": [{"suiteID": 5, "suiteNameTextMapHash": 1}],
    "events": [{"eventType": "HOME_AVATAR_REWARD_EVENT", "eventID": 2101, "furnitureSuitID": 5, "avatarID": 9},
               {"eventType": "HOME_AVATAR_REWARD_EVENT", "eventID": 1, "furnitureSuitID": 5, "avatarID": 9}],
    "materials": [{"id": 380001, "itemUse": [{"useOp": "ITEM_USE_UNLOCK_FURNITURE_FORMULA", "useParam": ["360001"]}]},
                  {"id": 350005, "itemUse": [{"useOp": "ITEM_USE_UNLOCK_FURNITURE_SUITE", "useParam": ["5"]}]}],
    "goods": [{"shopType": 1048, "itemId": 380001, "itemCount": 1, "beginTime": "2020", "endTime": "2035",
               "costItems": [{"id": 204, "count": 120}, {}], "buyLimit": 1}],
    "furniture": [{"id": 360001, "nameTextMapHash": 2, "sourceTextList": [4]}],
    "make": [{"furnitureItemID": 360001}],
    "avatars": [{"id": 9, "nameTextMapHash": 3}],
}
sets, furnishings, problems = g.build(tables, {5: [360001, 360001]}, "2026")
assert not problems
assert sets[0]["characters"] == [{"id": 9, "name": "Amber", "event": 2101}]  # test event 1 is left out
assert sets[0]["components"] == [{"id": 360001, "qty": 2}]
assert sets[0]["blueprint_item"] == 350005 and sets[0]["shop"] is None
assert furnishings[0]["blueprint"]["price"] == 120 and furnishings[0]["craftable"]
assert furnishings[0]["source"] == ["Sold in the Depot"]
print("furnishing data generator: ok")
