const assert = require('assert');
const P = require('../ui/home_planner.js');
const n = P.normName;
// Garb for Glorious Gourmet: components and characters as listed on the wiki's Furnishing Set page (19 pieces).
const garb = { name: 'Garb for Glorious Gourmet', place: 'indoor', characters: ['Furina','Navia','Escoffier'], components: [
  ['"Chill Afternoon Tea Time"',2],['"Steady Stately Stability"',2],['Floral Arrangement: "Nearly Aquamarine"',2],['"Witness to Great Focus"',3],
  ['"Comfort of a Home Away From Home"',2],['Mallow Wood "Sturdy" Cargo Container',1],['"Maison Cardinalice\'s Musical Tone"',1],
  ['Floral Arrangement: "Art of Contrast"',2],['Restaurant Rug: "Bathing in the Breeze"',4]].map(([name,qty])=>({name,qty})) };
assert.strictEqual(garb.components.reduce((a,c)=>a+c.qty,0), 19);
const small = { name: 'Small Set', characters: ['Amber','Kaeya'], components: [{name:'Chair',qty:2},{name:'Table',qty:1}] };
const shared = { name: 'Shared Set', characters: ['Diluc'], components: [{name:'Chair',qty:1}] };
const special = { name: 'Special Set', characters: ['Jean','Lisa','Mona'], components: [{name:'Mirror Lamp',qty:1}] };
const fr = (name, obtain, item_id=null) => ({ key: n(name), name, item_id, obtain });
const furnishings = [
  ...garb.components.map((c,i)=>fr(c.name,{depot:{list:160,discounted:120}}, 1000+i)),
  fr('Garb for Glorious Gourmet',{depot:{list:240,discounted:180}}),
  fr('Small Set',{depot:{list:240,discounted:180}}), fr('Chair',{depot:{list:160,discounted:120}}, 2000), fr('Table',{depot:{list:80}}, 2001),
  fr('Shared Set',{depot:{list:240,discounted:180}}),
  fr('Special Set',{depot:{list:240,discounted:180}}), fr('Mirror Lamp',{special:[{kind:'Adeptal Mirror',detail:'Round 3'}]}),
];
const data = { sets: [garb, small, shared, special], furnishings };
const chars = new Set(['Furina','Escoffier','Amber','Kaeya','Diluc','Jean','Lisa','Mona']);
const st = (o={}) => ({ learnedSets: [], learnedBlueprints: [], owned: {}, claimed: [], ...o });

// cost: set blueprint 180 + 9 unique component blueprints x 120, pieces do not matter
let r = P.rank(data, st(), chars, {});
let g = r.ok.find(x=>x.name==='Garb for Glorious Gourmet');
assert.strictEqual(g.cost, 180 + 9*120); assert.strictEqual(g.gifts, 2); assert.strictEqual(g.piecesMissing, 19);
// Small Set: 180 + 120 + 80 (no discount on Table) = 380 for 2 gifts
let s = r.ok.find(x=>x.name==='Small Set'); assert.strictEqual(s.cost, 380); assert.strictEqual(s.gifts, 2);
// list price mode
r = P.rank(data, st(), chars, {priceMode:'list'});
assert.strictEqual(r.ok.find(x=>x.name==='Small Set').cost, 240+160+80);
// special blueprint goes to blocked with how-to
r = P.rank(data, st(), chars, {});
let sp = r.blocked.find(x=>x.name==='Special Set');
assert.ok(sp && sp.blockers[0].how[0].includes('Adeptal Mirror') && sp.cost === 180);
// learned blueprints/sets cost nothing; owned pieces reduce pieces missing only
r = P.rank(data, st({learnedSets:[n('Small Set')], learnedBlueprints:[n('Chair')], owned:{2000:2}}), chars, {});
s = r.ok.find(x=>x.name==='Small Set'); assert.strictEqual(s.cost, 80); assert.strictEqual(s.piecesMissing, 1);
// fully known set is free and sorts first
r = P.rank(data, st({learnedSets:[n('Small Set')], learnedBlueprints:[n('Chair'),n('Table')]}), chars, {});
assert.strictEqual(r.ok[0].name, 'Small Set'); assert.ok(r.ok[0].free);
// claimed gifts are not counted again
r = P.rank(data, st({claimed:[n('Small Set')+'|Amber', n('Small Set')+'|Kaeya']}), chars, {});
assert.ok(!r.ok.some(x=>x.name==='Small Set'));
// unowned characters do not count
r = P.rank(data, st(), new Set(['Furina']), {});
assert.strictEqual(r.ok.find(x=>x.name==='Garb for Glorious Gourmet').gifts, 1);
// plan: shared blueprints are paid once -> Shared Set after Small Set only costs its own blueprint (Chair already known)
let pl = P.plan(data, st(), chars, {});
const names = pl.steps.map(x=>x.name);
assert.ok(names.indexOf('Shared Set') > names.indexOf('Small Set') || names.indexOf('Shared Set') === -1);
const sharedStep = pl.steps.find(x=>x.name==='Shared Set'); assert.strictEqual(sharedStep.cost, 180);
assert.ok(!names.includes('Special Set'));
// budget stops the plan
pl = P.plan(data, st(), chars, {budget: 400});
assert.ok(pl.spent <= 400); assert.ok(pl.steps.length >= 1);
// special sets can be included on request
pl = P.plan(data, st(), chars, {includeBlocked:true});
assert.ok(pl.steps.some(x=>x.name==='Special Set'));
// Directly bought items: price per piece (not once), limited by the shop's stock, and "known" = already have them all.
const rug = { name: 'Rug Set', characters: ['Amber'], components: [{name:'Stone Lantern',qty:3},{name:'Chair',qty:1}] };
const d2 = { sets: [rug], furnishings: [fr('Rug Set',{depot:{list:240,discounted:180}}), fr('Stone Lantern',{direct:{list:100,stock:3}}, 3000), fr('Chair',{depot:{list:160,discounted:120}},2000)] };
r = P.rank(d2, st(), chars, {});
let rs = r.ok.find(x=>x.name==='Rug Set'); assert.strictEqual(rs.cost, 180 + 3*100 + 120);           // 3 lanterns bought one by one
r = P.rank(d2, st({owned:{3000:2}}), chars, {}); assert.strictEqual(r.ok.find(x=>x.name==='Rug Set').cost, 180 + 100 + 120);
r = P.rank(d2, st({learnedBlueprints:[n('Stone Lantern')]}), chars, {}); assert.strictEqual(r.ok.find(x=>x.name==='Rug Set').cost, 180 + 120);
const d3 = { sets: [{...rug, components:[{name:'Stone Lantern',qty:5}]}], furnishings: [d2.furnishings[0], d2.furnishings[1]] };
r = P.rank(d3, st(), chars, {}); assert.ok(r.blocked[0].blockers.some(b=>b.kind==='limit'));
console.log('home planner: all tests passed');
