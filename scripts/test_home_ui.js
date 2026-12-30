const fs = require('fs'); const assert = require('assert');
const app = fs.readFileSync(__dirname + '/../ui/app.js', 'utf8');
const block = app.slice(app.indexOf('// ==================== TEAPOT'), app.indexOf('(async () => {\n  await refreshAll(true);'));
global.HomePlanner = require('../ui/home_planner.js');
const out = {}; global.document = { getElementById: id => (out[id] = out[id] || { innerHTML: '' }) };
global.localStorage = { getItem: () => null, setItem() {} };
global.iconUrl = name => (name ? `icon:${name}` : '');
global.grouped = n => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ' ');
global.esc = s => String(s ?? '').replace(/[&<>"']/g, c => '&#' + c.charCodeAt(0) + ';');
globalThis.setInterval = () => 0;  // the countdown timer would keep node running
(0, eval)(block + '\nglobalThis.__h={live:homeLiveHtml,renderHome,setStatic:v=>homeStatic=v,setState:v=>homeState=v};');

const data = require('../src/data/furnishing_data.json');
__h.setStatic(data);
const everyone = [...new Set(data.sets.flatMap(s => s.characters.map(c => c.id)))];
const decoded = { bag: true, furnishings: true, sets: true, claimed: true, placed: true };
__h.setState({ characters: everyone, claimed: [], learned_sets: [], learned_furnishings: [], owned: {}, decoded });
__h.renderHome();
let html = out['page-home'].innerHTML;
assert(html.includes('Garb for Glorious Gourmet') && html.includes('Общие покупки') && !html.includes('Ещё не прочитано'));
assert(!html.includes('undefined') && !html.includes('NaN'));
__h.setState({ characters: [], owned: {}, decoded: {} }); __h.renderHome();
assert(out['page-home'].innerHTML.includes('Ещё не прочитано'));

// The currency and the queue count down by themselves; the jar only in whole hours.
const t = 1800000000;
const state = { coins: { count: 73, at: t }, jar: { amount: 30, max: 2400, next: t + 1800, rate: 30 },
  bounty: { amount: 10, max: 500, next: t + 60, rate: 5 }, rate_setting: null, trust_ten: true,
  crafts: [{ make_id: 1332, name: 'Bestest Little Nest', started: t, ready_at: t + 43200 }, { make_id: 601, name: 'Done', started: t - 90000, ready_at: t - 1 }] };
const counting = __h.live(state, t);
assert(counting.includes('30 / 2 400') && counting.includes('103') && counting.includes('10 / 500') && counting.includes('12 ч 0 мин') && counting.includes('Готово'), counting);
assert(__h.live(state, t + 1799).includes('30 / 2 400'));
assert(__h.live(state, t + 1800).includes('60 / 2 400'));
assert(__h.live(state, t + 5399).includes('60 / 2 400'));
const full = __h.live(state, t + 1000000);
assert(full.includes('2 400 / 2 400') && full.includes('500 / 500'), full);
const unknown = __h.live({ jar: { amount: 30, max: 2400, next: t, rate: null } }, t + 10);
assert(unknown.includes('30 / 2 400'), unknown);

// The bounty only comes from the game: it is listed even before that.
assert(unknown.includes('Награда обители') && unknown.includes('Откройте ранг доверия'), unknown);

// A program older than the page is told apart.
__h.setState({ characters: [], owned: {}, decoded: {} }); __h.renderHome();
assert(out['page-home'].innerHTML.includes('Программа старее интерфейса'));
__h.setState({ build: 1, characters: [], owned: {}, decoded: {} }); __h.renderHome();
assert(!out['page-home'].innerHTML.includes('Программа старее интерфейса'));

// Every Russian text of the page has an English one.
const i18n = fs.readFileSync(__dirname + '/../ui/i18n.js', 'utf8');
const dict = (0, eval)('(' + i18n.slice(i18n.indexOf('{', i18n.indexOf('const DICT =')), i18n.indexOf('\n};', i18n.indexOf('const DICT =')) + 3).replace(/;\s*$/, '') + ')');
const keys = Object.keys(dict).sort((a, b) => b.length - a.length);
const re = new RegExp('(?<![А-Яа-яЁё])(?:' + keys.map(k => k.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/ /g, '\\s+')).join('|') + ')(?![А-Яа-яЁё])', 'g');
__h.setState({ characters: everyone, claimed: [], learned_sets: [], learned_furnishings: [], owned: {}, decoded }); __h.renderHome();
let pages = out['page-home'].innerHTML + counting + full + unknown + __h.live({}, t);
__h.setState({ characters: [], owned: {}, decoded: {} }); __h.renderHome(); pages += out['page-home'].innerHTML;
const left = pages.split(/<[^>]*>/).map(t => t.replace(re, m => dict[m.replace(/\s+/g, ' ')])).filter(t => /[А-Яа-яЁё]/.test(t));
assert.deepStrictEqual([...new Set(left)].slice(0, 20), []);
__h.setStatic({ sets: [], furnishings: [] }); __h.renderHome();
assert(out['page-home'].innerHTML.includes('gen_furnishing_data.py'));
console.log('home page render: ok');
