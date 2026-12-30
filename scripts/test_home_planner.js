const assert = require('assert');
const P = require('../ui/home_planner.js');

const price = (p, extra = {}) => ({ item_id: 1, price: p, limit: null, daily: false, ...extra });
const bp = (id, p = 100) => ({ id, name: 'F' + id, craftable: true, blueprint: price(p) });
const set = (id, characters, components, shop = 200) => ({
  id, name: 'Set ' + id, shop: shop === null ? null : price(shop),
  characters: characters.map(c => ({ id: c, name: 'C' + c, event: id * 100 + c })),
  components: components.map(([cid, qty]) => ({ id: cid, qty })),
});
const state = (o = {}) => ({ characters: [1, 2, 3], claimed: [], learned_sets: [], learned_furnishings: [], owned: {}, ...o });
const byName = (r, name) => [...r.ok, ...r.blocked].find(x => x.name === name);

// Two sets that share a blueprint: each is charged half of it, and it is paid once in the plan.
let data = { furnishings: [bp(10), bp(11), bp(12)], sets: [set(1, [1], [[10, 2], [11, 1]]), set(2, [2], [[10, 4], [12, 1]])] };
let r = P.rank(data, state());
assert.strictEqual(byName(r, 'Set 1').cash, 400);
assert.strictEqual(byName(r, 'Set 1').cost, 350);
assert.deepStrictEqual(byName(r, 'Set 1').sharedWith, ['Set 2']);
assert.strictEqual(byName(r, 'Set 1').pieces, 3);
let pl = P.plan(data, state());
assert.deepStrictEqual(pl.steps.map(s => s.cash), [400, 300]);
assert.strictEqual(pl.spent, 700);
assert.strictEqual(pl.gifts, 2);

// A set whose gifts are all claimed (or of characters not owned) is not listed and shares nothing.
r = P.rank(data, state({ claimed: [202] }));
assert.ok(!byName(r, 'Set 2'));
assert.strictEqual(byName(r, 'Set 1').cost, 400);
assert.ok(!byName(P.rank(data, state({ characters: [1] })), 'Set 2'));

// Learned blueprints and sets, and owned pieces, cost nothing.
r = P.rank(data, state({ learned_sets: [1], learned_furnishings: [10], owned: { 11: 1 } }));
assert.strictEqual(byName(r, 'Set 1').cost, 0);
assert.strictEqual(r.ok[0].name, 'Set 1');
assert.strictEqual(byName(r, 'Set 1').pieces, 2);

// Items bought as such: per missing piece, shared by the piece.
data = {
  furnishings: [{ id: 20, name: 'Lantern', craftable: false, direct: price(10, { limit: 3, daily: true }) }],
  sets: [set(1, [1], [[20, 5]]), set(2, [2], [[20, 2]])],
};
r = P.rank(data, state({ owned: { 20: 1 } }));
assert.strictEqual(byName(r, 'Set 1').cash, 240);
assert.strictEqual(byName(r, 'Set 1').cost, 200 + 5 + 30);
assert.strictEqual(byName(r, 'Set 2').cost, 200 + 5);
assert.strictEqual(byName(r, 'Set 1').notes.length, 1);
pl = P.plan(data, state({ owned: { 20: 1 } }));
assert.strictEqual(pl.spent, 200 + 40 + 200);

// Order: free first; equal prices by gifts; then fewer pieces to make.
data = { furnishings: [bp(10), bp(11)], sets: [set(1, [1], [[10, 1]]), set(2, [1, 2], [[11, 1]]), set(3, [3], [[11, 9]])] };
r = P.rank(data, state({ learned_sets: [1, 2, 3], learned_furnishings: [10, 11] }));
assert.deepStrictEqual(r.ok.map(x => x.id), [2, 1, 3]);

// What coins can't buy is listed apart, and doesn't lower the price of the others unless asked for.
data = {
  furnishings: [bp(10), { id: 30, name: 'Mirror', craftable: true, source: ['Adeptal Mirror'] }],
  sets: [set(1, [1], [[10, 1]]), set(2, [2], [[10, 1], [30, 1]]), set(3, [3], [[10, 1]], null)],
};
r = P.rank(data, state());
assert.deepStrictEqual(r.ok.map(x => x.id), [1]);
assert.strictEqual(byName(r, 'Set 1').cost, 300);
assert.deepStrictEqual(byName(r, 'Set 2').blockers[0].how, ['Adeptal Mirror']);
assert.ok(byName(r, 'Set 3').blockers[0].isSet);
assert.ok(byName(P.rank(data, state(), { includeBlocked: true }), 'Set 1').cost < 300);

// The budget is what is paid, not the shared price.
assert.strictEqual(P.plan(data, state(), { budget: 299 }).steps.length, 0);
assert.strictEqual(P.plan(data, state(), { budget: 300 }).steps.length, 1);

// Planner characters that are not there yet count only when asked for.
data = { furnishings: [bp(10)], sets: [set(1, [1, 2], [[10, 1]])] };
const soon = state({ characters: [], planned: [2] });
assert.strictEqual(P.rank(data, soon).ok.length, 0);
assert.strictEqual(P.rank(data, soon, { includePlanned: true }).ok[0].gifts, 1);
assert.strictEqual(P.plan(data, soon, { includePlanned: true }).gifts, 1);

// The shipped data: sizes, and that gift sets have pieces and prices.
const real = require('../src/data/furnishing_data.json');
const gifts = real.sets.filter(s => s.characters.length);
assert.ok(gifts.length >= 88 && gifts.every(s => s.components.length));
assert.strictEqual(real.sets.find(s => s.name === 'Garb for Glorious Gourmet').components.reduce((a, c) => a + c.qty, 0), 19);
const everyone = [...new Set(gifts.flatMap(s => s.characters.map(c => c.id)))];
const full = P.rank(real, state({ characters: everyone }));
assert.strictEqual(full.ok.length + full.blocked.length, gifts.length);
assert.ok(P.plan(real, state({ characters: everyone })).steps.length === full.ok.length);
console.log(`home planner: all tests passed (${full.ok.length} buyable sets, ${full.blocked.length} need another route)`);
