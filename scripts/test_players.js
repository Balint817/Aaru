const assert = require('assert');
const Players = require('../ui/players.js');

const now = 1800000000;
const player = (uid, name, over) => ({ uid, name, signature: '', ar: 60, wl: 9, join: 2, in_world: 1, platform: 3,
  character: 0, blocks_you: false, listed_at: now, ...over });
const all = [
  player(700000001, 'Zed', { ar: 45, wl: 6, platform: 13, listed_at: now - 4000 }),
  player(700000002, 'kirkirch', { join: 1, in_world: 2, platform: 2, blocks_you: true }),
  player(700000003, 'Solrey', { signature: 'new hu tao meta', character: 10000046 }),
];
const names = f => Players.filter(all, { sort: 'name', ...f }, now).map(p => p.name);

// Zed was last listed over an hour ago, so is kept but not shown.
assert.deepStrictEqual(names({}), ['kirkirch', 'Solrey']);
all[0].listed_at = now - 3000;
assert.deepStrictEqual(names({}), ['kirkirch', 'Solrey', 'Zed']);
assert.deepStrictEqual(names({ q: 'HU TAO' }), ['Solrey']);
assert.deepStrictEqual(names({ arMax: '50' }), ['Zed']);
assert.deepStrictEqual(names({ uidFrom: '700000002', uidTo: '700000002' }), ['kirkirch']);
assert.deepStrictEqual(names({ seen: '10' }), ['kirkirch', 'Solrey']);
assert.deepStrictEqual(names({ join: '1' }), ['kirkirch']);
assert.deepStrictEqual(names({ world: 'guests' }), ['kirkirch']);
assert.deepStrictEqual(names({ platform: 'other' }), ['Zed']);
assert.deepStrictEqual(names({ platform: '3' }), ['Solrey']);
assert.deepStrictEqual(names({ signature: 'yes' }), ['Solrey']);
assert.deepStrictEqual(names({ character: '10000046' }), ['Solrey']);
assert.deepStrictEqual(names({ notBlocked: true }), ['Solrey', 'Zed']);
assert.deepStrictEqual(names({ sort: 'ar' }), ['kirkirch', 'Solrey', 'Zed']);
assert.deepStrictEqual(names({ sort: 'ar', reverse: true }), ['Zed', 'kirkirch', 'Solrey']);
const friends = [
  player(700000004, 'Van', { friend: true, nickname: 'VanQu1shED', online: true, checked_at: now - 60,
    showcase: [{ avatar: 10000052, level: 90, constellation: 3 }], active_at: now - 100 }),
  player(700000005, 'Old', { friend: true, online: true, checked_at: now - 7200, active_at: now - 9000 }),
];
const among = f => Players.filter([...all, ...friends], { sort: 'name', ...f }, now).map(p => p.name);
assert.deepStrictEqual(among({ q: 'shed' }), ['Van']);
assert.deepStrictEqual(among({ friends: 'yes' }), ['Old', 'Van']);
assert.deepStrictEqual(among({ friends: 'no' }), ['kirkirch', 'Solrey', 'Zed']);
assert.deepStrictEqual(among({ online: true }), ['Van']);
assert.deepStrictEqual(among({ showcase: '10000052' }), ['Van']);
assert.deepStrictEqual(among({ friends: 'yes', sort: 'active' }), ['Van', 'Old']);
const born = { birthday: [3, 26] };
assert.ok(Players.isBirthday(born, new Date(2027, 2, 26)));
assert.ok(!Players.isBirthday(born, new Date(2027, 2, 27)) && !Players.isBirthday({}, new Date(2027, 2, 26)));
// Birthday ranges may be open at either end, or run over the new year.
const march = [3, 26];
assert.ok(Players.birthdayWithin(march, { bornFromMonth: '3', bornToMonth: '3' }));
assert.ok(!Players.birthdayWithin(march, { bornFromMonth: '3', bornFromDay: '27' }));
assert.ok(Players.birthdayWithin([1, 2], { bornFromMonth: '12', bornFromDay: '25', bornToMonth: '1', bornToDay: '5' }));
assert.ok(!Players.birthdayWithin(march, { bornFromMonth: '12', bornToMonth: '1' }));
assert.ok(Players.birthdayWithin(undefined, {}) && !Players.birthdayWithin(undefined, { bornToMonth: '5' }));
assert.deepStrictEqual(Players.paged([1, 2, 3, 4, 5], 9, 2), { items: [5], page: 3, pages: 3 });
// Older ones are shown only when asked for; a looked-up profile counts as seen.
const old = [player(700000006, 'Gone', { listed_at: now - 9000, met: { visits: 1 } }), player(700000007, 'Past', { listed_at: now - 9000 }),
  player(700000008, 'Looked', { listed_at: null, viewed_at: now - 10, profile: {} })];
const aged = f => Players.filter(old, { sort: 'name', ...f }, now).map(p => p.name);
assert.deepStrictEqual(aged({}), ['Looked']);
assert.deepStrictEqual(aged({ age: 'old' }), ['Gone', 'Past']);
assert.deepStrictEqual(aged({ age: 'all', met: 'no', friends: 'no' }), ['Looked', 'Past']);
assert.deepStrictEqual(aged({ age: 'all', profile: 'yes' }), ['Looked']);
// The co-op history is searched by player and by character, and pings are graded.
const Coop = require('../ui/coop.js');
// Those without a name are kept, not shown.
const nameless = { player: { uid: 5, name: '', signature: '' }, characters: [], showcase: [] };
assert.strictEqual(Coop.filter([nameless], '').length, 0);
assert.strictEqual(Coop.filter([nameless], '5').length, 0);
const visitors = [{ player: { uid: 7, name: 'Alt', signature: '' }, characters: [{ name: 'Zhongli' }], showcase: [] }];
assert.strictEqual(Coop.filter(visitors, 'zhong').length, 1);
assert.strictEqual(Coop.filter(visitors, 'skirk').length, 0);
const pair = [{ player: { uid: 1, name: 'B', friend: true, ar: 60, psn: 'x' }, visits: 3, last_seen: now, first_seen: 1, characters: [], showcase: [] },
  { player: { uid: 2, name: 'A', ar: 40 }, visits: 1, last_seen: now - 700000, first_seen: 2, characters: [], showcase: [] }];
const uids = (f, q = '') => Coop.filter(pair, q, () => true, f, { 1: 5 }, now).map(v => v.player.uid);
assert.deepStrictEqual(uids({}), [1, 2]);
assert.deepStrictEqual(uids({ sort: 'name' }), [2, 1]);
assert.deepStrictEqual(uids({ friends: 'no' }), [2]);
assert.deepStrictEqual(uids({ last: 'older' }), [2]);
assert.deepStrictEqual(uids({ here: true, account: true, visitsMin: '2' }), [1]);
pair[0].mark = { until: null };
assert.deepStrictEqual(uids({ marked: 'yes' }), [1]);
assert.deepStrictEqual(uids({ marked: 'no' }), [2]);
delete pair[0].mark;
assert.deepStrictEqual(uids({ arMax: '50' }), [2]);
assert.deepStrictEqual(uids({}, 'x'), [1]);
assert.strictEqual(Coop.pingClass(5), 'good');
assert.strictEqual(Coop.pingClass(300), 'bad');
console.log('players: ok');
