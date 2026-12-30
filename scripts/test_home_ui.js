const fs = require('fs'); const assert = require('assert');
const app = fs.readFileSync(__dirname + '/../ui/app.js', 'utf8');
const block = app.slice(app.indexOf('// ==================== TEAPOT'), app.indexOf('(async () => {\n  await refreshAll(true);'));
global.HomePlanner = require('../ui/home_planner.js');
const out = {}; global.document = { getElementById: id => (out[id] = out[id] || { innerHTML: '' }) };
global.localStorage = { getItem: () => null, setItem() {} };
global.grouped = n => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ' ');
global.esc = s => String(s ?? '').replace(/[&<>"']/g, c => '&#' + c.charCodeAt(0) + ';');
(0, eval)(block + '\nglobalThis.__h={renderHome,setStatic:v=>homeStatic=v,setState:v=>homeState=v};');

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

// Every Russian text of the page has an English one.
const i18n = fs.readFileSync(__dirname + '/../ui/i18n.js', 'utf8');
const dict = (0, eval)('(' + i18n.slice(i18n.indexOf('{', i18n.indexOf('const DICT =')), i18n.indexOf('\n};', i18n.indexOf('const DICT =')) + 3).replace(/;\s*$/, '') + ')');
const keys = Object.keys(dict).sort((a, b) => b.length - a.length);
const re = new RegExp('(?<![А-Яа-яЁё])(?:' + keys.map(k => k.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/ /g, '\\s+')).join('|') + ')(?![А-Яа-яЁё])', 'g');
__h.setState({ characters: everyone, claimed: [], learned_sets: [], learned_furnishings: [], owned: {}, decoded }); __h.renderHome();
let pages = out['page-home'].innerHTML;
__h.setState({ characters: [], owned: {}, decoded: {} }); __h.renderHome(); pages += out['page-home'].innerHTML;
const left = pages.split(/<[^>]*>/).map(t => t.replace(re, m => dict[m.replace(/\s+/g, ' ')])).filter(t => /[А-Яа-яЁё]/.test(t));
assert.deepStrictEqual([...new Set(left)].slice(0, 20), []);
__h.setStatic({ sets: [], furnishings: [] }); __h.renderHome();
assert(out['page-home'].innerHTML.includes('gen_furnishing_data.py'));
console.log('home page render: ok');
