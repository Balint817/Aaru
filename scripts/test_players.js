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

assert.deepStrictEqual(names({}), ['kirkirch', 'Solrey', 'Zed']);
assert.deepStrictEqual(names({ q: 'HU TAO' }), ['Solrey']);
assert.deepStrictEqual(names({ arMax: '50' }), ['Zed']);
assert.deepStrictEqual(names({ uidFrom: '700000002', uidTo: '700000002' }), ['kirkirch']);
assert.deepStrictEqual(names({ seen: '60' }), ['kirkirch', 'Solrey']);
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
// The co-op history is searched by player and by character, and pings are graded.
const Coop = require('../ui/coop.js');
const visitors = [{ player: { uid: 7, name: 'Alt', signature: '' }, characters: [{ name: 'Zhongli' }], showcase: [] }];
assert.strictEqual(Coop.filter(visitors, 'zhong').length, 1);
assert.strictEqual(Coop.filter(visitors, 'skirk').length, 0);
assert.strictEqual(Coop.pingClass(5), 'good');
assert.strictEqual(Coop.pingClass(300), 'bad');
console.log('players: ok');
