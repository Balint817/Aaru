// Those met in co-op: the characters they brought, what their profiles told, and their pings.
// The first part only works on the data (scripts/test_players.js runs it), the rest draws the page.
const Coop = (() => {
  // Those whose name the game has not told are kept, but not shown.
  const named = visitors => visitors.filter(v => v.player.name);
  // `born` is the test of a birthday against the range asked for, `here` the pings of those in the
  // world.  Without a sort the order stays: those in the world first, then the latest.
  function filter(visitors, q, born = () => true, f = {}, here = {}, now = 0) {
    const needle = String(q || '').trim().toLowerCase();
    const num = value => (value === '' || value === undefined || value === null ? null : Number(value));
    const within = (value, min, max) => (num(min) === null || value >= num(min)) && (num(max) === null || value <= num(max));
    const found = named(visitors).filter(v => {
      const p = v.player;
      if (!born(p.birthday || v.profile?.birthday)) return false;
      if (f.marked && Boolean(v.mark) !== (f.marked === 'yes')) return false;
      if (f.friends && Boolean(p.friend) !== (f.friends === 'yes')) return false;
      if (f.platform && String(p.platform) !== f.platform) return false;
      if (!within(p.ar, f.arMin, f.arMax) || !within(p.wl, f.wlMin, f.wlMax) || !within(v.visits, f.visitsMin)) return false;
      // Someone who only asked to join was never met.
      if (f.last && !v.visits && v.requested_at) return false;
      if (f.last === 'older' && !(now - v.last_seen > 604800)) return false;
      if (f.last !== 'older' && num(f.last) !== null && !(now - v.last_seen <= num(f.last))) return false;
      if (f.profile && Boolean(v.profile) !== (f.profile === 'yes')) return false;
      if (f.details && (!v.profile || v.profile.details_shown !== (f.details === 'shown'))) return false;
      if (f.account && !(p.psn || p.gamertag)) return false;
      if (f.here && here[p.uid] === undefined) return false;
      return [p.name, p.nickname, p.uid, p.signature, p.psn, p.gamertag,
        ...v.characters.map(c => c.name), ...v.showcase.map(c => c.name)].join('\n').toLowerCase().includes(needle);
    });
    const value = {
      name: v => v.player.name.toLowerCase(), ar: v => v.player.ar, visits: v => v.visits, first: v => v.first_seen,
    }[f.sort];
    // Names go up, everything else down, unless turned round.
    if (value) {
      const way = f.sort === 'name' ? 1 : -1;
      found.sort((x, y) => (value(x) < value(y) ? -way : value(x) > value(y) ? way : 0));
    }
    return f.reverse ? found.reverse() : found;
  }
  const pingClass = ms => (ms < 80 ? 'good' : ms < 180 ? 'fair' : 'bad');
  return { filter, named, pingClass };
})();

if (typeof module !== 'undefined') module.exports = Coop;

let coopData = null;
let coopQuery = '';
let coopPage = 1;
const COOP_PAGE_SIZE = 10;
const COOP_DEFAULTS = {
  marked: '', friends: '', platform: '', arMin: '', arMax: '', wlMin: '', wlMax: '', visitsMin: '', last: '', profile: '',
  details: '', account: false, here: false, sort: '', reverse: false,
  bornFromMonth: '', bornFromDay: '', bornToMonth: '', bornToDay: '',
};
let coopFilter = { ...COOP_DEFAULTS };

function coopSet(key, value) {
  if (key === 'q') coopQuery = value;
  else coopFilter[key] = value;
  coopPage = 1;
  coopRemoveAsked = null;
  renderCoopList();
}

// Removing is asked for twice.  What is removed is what was there at the first click.
function coopAskRemove(key, uids) {
  if (coopRemoveAsked?.key !== key) {
    coopRemoveAsked = { key, uids };
    renderCoopList();
    return;
  }
  const chosen = coopRemoveAsked.uids;
  coopRemoveAsked = null;
  invoke('remove_coop', { uids: chosen }).then(() => loadPageData('coop', true));
}

const coopRemoveOne = uid => coopAskRemove(String(uid), [uid]);
const coopRemoveFound = () => coopAskRemove('found', coopFound().map(v => v.player.uid));
const coopRemoveNameless = () => coopAskRemove('nameless', coopData.visitors.filter(v => !v.player.name).map(v => v.player.uid));

const coopFound = () => Coop.filter(coopData.visitors, coopQuery, birthday => Players.birthdayWithin(birthday, coopFilter),
  coopFilter, coopData.pings, Math.floor(Date.now() / 1000));

function coopReset() {
  coopQuery = '';
  coopFilter = { ...COOP_DEFAULTS };
  coopPage = 1;
  coopRemoveAsked = null;
  renderCoop();
}

// From the Players tab to the same player here.
function coopShow(uid) {
  coopQuery = String(uid);
  coopFilter = { ...COOP_DEFAULTS };
  coopPage = 1;
  setPage('coop');
  renderCoop();
}

function coopRemoveButton(key, call, text) {
  const asked = coopRemoveAsked?.key === key;
  return `<button class="btn btn-sm ${asked ? 'btn-danger' : 'btn-ghost'}" onclick="${call}">${asked ? '<span>Точно удалить?</span>' : text}</button>`;
}

function coopGo(page) {
  coopPage = page;
  renderCoopList();
  document.getElementById('coopList')?.scrollIntoView({ block: 'start' });
}
let coopClearAsked = false;
let coopRevision = 0;
let coopRemoveAsked = null;
const coopOpen = new Set();

const coopImage = (name, type) => (name
  ? `<img class="${type}" src="${iconUrl(name)}" loading="lazy" onerror="this.style.visibility='hidden'" />`
  : `<span class="${type}"></span>`);

const coopDate = secs => new Date(secs * 1000)
  .toLocaleDateString(window.AaruI18n?.lang === 'en' ? 'en-GB' : 'ru-RU', { day: 'numeric', month: 'long', year: 'numeric' });

// [HP, most HP, energy, most energy]
const coopHealthHtml = v => (v ? `<span>HP сейчас:</span> ${Math.round(v[0])} / ${Math.round(v[1])}${v[3] ? ` · <span>Энергия:</span> ${Math.floor(v[2])} / ${Math.round(v[3])}` : ''}` : '');

const coopPingHtml = ms => (ms === undefined ? '' : `<span class="co-ping co-${Coop.pingClass(ms)}">${ms} <span>мс</span></span>`);

function coopCharacterHtml(uid, c) {
  const key = `${uid}:${c.avatar}`;
  const stats = c.stats.map(([name, value]) => `<span class="co-stat"><span class="sub" translate="no">${esc(name)}</span> ${esc(value)}</span>`).join('');
  const artifacts = c.artifacts.map(a => `<div class="co-artifact">
      ${coopImage(a.icon, 'co-small')}
      <div><div><span translate="no">${esc(a.set || '?')}</span> <span class="sub">+${a.level}</span></div>
      ${a.main ? `<div class="sub" translate="no">${esc(a.main[0])} ${esc(a.main[1])}${a.subs.length ? ' · ' + a.subs.map(s => `${esc(s[0])} ${esc(s[1])}`).join(', ') : ''}</div>` : ''}</div>
    </div>`).join('');
  const unknownRolls = c.artifacts.some(a => !a.main);
  const sets = {};
  c.artifacts.forEach(a => { if (a.set) sets[a.set] = (sets[a.set] || 0) + 1; });
  const bonuses = Object.entries(sets).filter(([, n]) => n >= 2)
    .map(([name, n]) => `${esc(name)} ×${n >= 4 ? 4 : 2}`).join(', ');
  return `<div class="co-char">
    <div class="co-char-head">
      ${coopImage(c.icon, 'co-face')}
      <div class="home-main">
        <div><strong translate="no">${esc(c.name)}</strong> <span class="sub">Lv ${c.level} · C${c.constellation}${c.talents.length ? ' · ' + c.talents.join('/') : ''}</span></div>
        ${c.weapon ? `<div class="sub"><span translate="no">${esc(c.weapon.name)}</span> · Lv ${c.weapon.level} · R${c.weapon.refine}</div>` : ''}
        ${bonuses ? `<div class="sub" translate="no">${bonuses}</div>` : ''}
        ${c.obtained ? `<div class="sub"><span>Получен:</span> <span translate="no">${coopDate(c.obtained)}</span></div>` : ''}
      </div>
    </div>
    <div class="co-health" data-health="${key}">${coopHealthHtml(coopData.health?.[key])}</div>
    <div class="co-stats">${stats}</div>
    <details ${coopOpen.has(key) ? 'open' : ''} ontoggle="coopToggle('${key}', this.open)">
      <summary class="sub"><span>Артефакты и подробности</span></summary>
      ${artifacts || '<div class="sub">Нет артефактов</div>'}
      ${unknownRolls ? '<div class="sub">Основные и дополнительные характеристики артефактов видны, только если открыть персонажа в профиле.</div>' : ''}
      <div class="sub">${c.from_profile ? '<span>Характеристики из профиля</span>' : '<span>Характеристики в мире, без еды, зелий и временных усилений</span>'}
        ${c.friendship ? ` · <span>дружба:</span> ${c.friendship}` : ''} · <span>записано:</span> <span translate="no">${coopDate(c.seen_at)}</span></div>
    </details>
  </div>`;
}

function coopProfileHtml(v) {
  const p = v.profile;
  const player = v.player;
  const chips = p ? profileChips(p) : [];
  if (player.friend) chips.unshift('<span>друг</span>');
  if (player.birthday) {
    const day = new Date(2000, player.birthday[0] - 1, player.birthday[1])
      .toLocaleDateString(window.AaruI18n?.lang === 'en' ? 'en-GB' : 'ru-RU', { day: 'numeric', month: 'long' });
    chips.push(`<span>день рождения:</span> <span translate="no">${day}</span>`);
  }
  const all = chips.map(c => `<span class="pill">${c}</span>`).join('') + accountHtml(player);
  const hint = p ? '' : '<div class="sub">Откройте профиль этого игрока в меню совместной игры, чтобы дополнить запись.</div>';
  return `${all ? `<div class="pl-chips">${all}</div>` : ''}${hint}`;
}

function coopVisitorHtml(v, pings, now) {
  const player = v.player;
  const here = pings[player.uid] !== undefined;
  // `onlyAsked`: asked to join and was never in the world.  `asked`: asked since last being there.
  const onlyAsked = !here && !v.visits && Boolean(v.requested_at);
  const asked = !here && v.requested_at && (onlyAsked || v.requested_at > v.last_seen)
    ? `<span>просил войти:</span> ${playersAgo(v.requested_at, now)}` : '';
  const met = onlyAsked ? ''
    : `${here ? '<span class="pl-online">сейчас в мире</span>' : `<span>был в мире:</span> ${playersAgo(v.last_seen, now)}`}`;
  const shown = v.showcase.map(c => `<div class="co-shown">${coopImage(c.icon, 'co-small')}
    <span><span translate="no">${esc(c.name)}</span> <span class="sub">Lv ${c.level} · C${c.constellation ?? '?'}</span></span></div>`).join('');
  const mark = !v.mark ? ''
    : `<span class="pill co-mark"><span>★ <span>отмечен</span>${v.mark.until ? `: <span>ещё</span> ${Math.max(1, Math.ceil((v.mark.until - now) / 60))} <span>мин</span>` : ''}</span></span>`;
  const markButtons = v.mark
    ? `<button class="btn btn-sm btn-ghost" onclick="coopMark(${player.uid}, false)">Снять метку</button>`
    : `<button class="btn btn-sm btn-ghost" onclick="coopMark(${player.uid}, true, 10)">☆ <span>Отметить на 10 минут</span></button>
        <button class="btn btn-sm btn-ghost" onclick="coopMark(${player.uid}, true)">☆ <span>Отметить навсегда</span></button>`;
  return `<div class="card co-card${v.mark ? ' co-marked' : ''}">
    <div class="co-head">
      ${coopImage(v.picture, 'pl-picture')}
      <div class="home-main">
        <div class="pl-line"><strong translate="no">${esc(player.name || '?')}</strong>${player.nickname ? `<span class="sub" translate="no">(${esc(player.nickname)})</span>` : ''}<span class="pl-uid">${player.uid}</span>${mark}
          ${player.ar ? `<span class="sub">AR ${player.ar} · WL ${player.wl}</span>` : ''}
          ${player.platform ? `<span class="sub">${Players.PLATFORMS[player.platform] || 'другая платформа'}</span>` : ''}</div>
        ${player.signature ? `<div class="sub" translate="no">${esc(player.signature)}</div>` : ''}
        <div class="sub">${[asked, met].filter(Boolean).join(' · ')}
          <span data-ping="${player.uid}">${coopPingHtml(pings[player.uid])}</span>
          ${onlyAsked ? '' : `· <span>встреч:</span> ${v.visits} · <span>впервые:</span> <span translate="no">${coopDate(v.first_seen)}</span>`}</div>
      </div>
      <div class="pl-side">
        <button class="btn btn-sm btn-primary" onclick="playersCopy(${player.uid})">Копировать UID</button>
        ${markButtons}
        ${coopRemoveButton(String(player.uid), `coopRemoveOne(${player.uid})`, '<span>Удалить</span>')}
      </div>
    </div>
    ${coopProfileHtml(v)}
    ${v.characters.length ? `<div class="co-grid">${v.characters.map(c => coopCharacterHtml(player.uid, c)).join('')}</div>` : ''}
    ${shown ? `<div class="sub">Из витрины профиля:</div><div class="co-showcase">${shown}</div>` : ''}
  </div>`;
}

function coopToggle(key, open) {
  if (open) coopOpen.add(key);
  else coopOpen.delete(key);
}

function renderCoopList() {
  const root = document.getElementById('coopList');
  if (!root || !coopData) return;
  const now = Math.floor(Date.now() / 1000);
  const found = coopFound();
  const nameless = coopData.visitors.length - Coop.named(coopData.visitors).length;
  const filtering = coopQuery.trim()
    || Object.keys(COOP_DEFAULTS).some(k => k !== 'sort' && k !== 'reverse' && String(coopFilter[k]) !== String(COOP_DEFAULTS[k]));
  const shown = Players.paged(found, coopPage, COOP_PAGE_SIZE);
  coopPage = shown.page;
  const empty = coopData.visitors.length > nameless
    ? 'Никто не подходит под фильтры.'
    : 'Пока никого. Записи появятся, когда в мире окажется другой игрок при запущенном захвате.';
  const actions = [
    filtering && found.length ? coopRemoveButton('found', 'coopRemoveFound()', `<span>Удалить найденных:</span> ${found.length}`) : '',
    nameless ? `<span class="sub"><span>без имени, скрыто:</span> ${nameless}</span>${coopRemoveButton('nameless', 'coopRemoveNameless()', '<span>Удалить их</span>')}` : '',
  ].join('');
  root.innerHTML = `
    ${actions ? `<div class="pl-line">${actions}</div>` : ''}
    ${pagerHtml(shown, 'coopGo')}
    ${shown.items.map(v => coopVisitorHtml(v, coopData.pings, now)).join('') || `<div class="card"><div class="sub">${empty}</div></div>`}
    ${pagerHtml(shown, 'coopGo')}`;
}

function renderCoop() {
  const root = document.getElementById('page-coop');
  if (!root || !coopData) return;
  const f = coopFilter;
  const number = (key, label, width = 60) => `<label class="home-rate">${label}
    <input type="number" style="width:${width}px;" value="${esc(f[key])}" oninput="coopSet('${key}', this.value)"></label>`;
  const select = (key, label, options) => `<label class="home-rate">${label}
    <select onchange="coopSet('${key}', this.value)">${options.map(([value, text]) =>
      `<option value="${value}"${String(f[key]) === String(value) ? ' selected' : ''}>${esc(text)}</option>`).join('')}</select></label>`;
  const check = (key, label) => homeCheck(!!f[key], `coopSet('${key}', ${!f[key]});renderCoop()`, label);
  root.innerHTML = `
    <div class="page-head">
      <div><div class="h1">Кооп</div>
      <div class="sub">Все, кто был с вами в одном мире: их персонажи, данные профиля и пинг.</div></div>
      <button class="btn btn-sm ${coopClearAsked ? 'btn-danger' : 'btn-ghost'}" onclick="coopClear()">${coopClearAsked ? 'Точно очистить?' : 'Очистить историю'}</button>
    </div>
    <div class="card home-block"><div class="home-options"><label class="home-rate">Игрок, UID или персонаж
      <input type="text" style="width:220px;" value="${esc(coopQuery)}" oninput="coopSet('q', this.value)"></label>
      ${number('arMin', 'AR от')} ${number('arMax', 'AR до')}
      ${number('wlMin', 'WL от', 50)} ${number('wlMax', 'WL до', 50)}
      ${number('visitsMin', 'Встреч от')}
      ${select('last', 'Был в мире', [['', 'когда угодно'], [3600, 'за час'], [86400, 'за сутки'], [604800, 'за неделю'], ['older', 'больше недели назад']])}
      ${select('marked', 'Метка', [['', 'все'], ['yes', 'отмеченные'], ['no', 'без метки']])}
      ${select('friends', 'Друзья', [['', 'неважно'], ['yes', 'только друзья'], ['no', 'без друзей']])}
      ${select('platform', 'Платформа', [['', 'любая'], ['3', 'ПК'], ['2', 'Android'], ['1', 'iOS']])}
      ${select('profile', 'Профиль', [['', 'неважно'], ['yes', 'открывался'], ['no', 'не открывался']])}
      ${select('details', 'Детали персонажей', [['', 'неважно'], ['shown', 'открыты'], ['hidden', 'скрыты']])}
      ${birthdayFilterHtml(f, 'coopSet')}
      ${check('account', 'Только с PSN или Xbox')}
      ${check('here', 'Только сейчас в мире')}
    </div>
    <div class="home-options" style="margin-top:14px;">
      ${select('sort', 'Сортировка', [['', 'по последней встрече'], ['first', 'по первой встрече'], ['visits', 'по числу встреч'], ['name', 'по имени'], ['ar', 'по AR']])}
      ${check('reverse', 'В обратном порядке')}
      <button class="btn btn-sm btn-ghost" onclick="coopReset()">Сбросить фильтры</button>
    </div></div>
    <div id="coopList"></div>`;
  renderCoopList();
}

async function coopMark(uid, on, minutes = null) {
  await invoke('mark_coop', { uid, on, minutes });
  await loadPageData('coop', true);
}

async function coopClear() {
  if (!coopClearAsked) {
    coopClearAsked = true;
    renderCoop();
    return;
  }
  coopClearAsked = false;
  await invoke('clear_coop');
  await loadPageData('coop', true);
}

// The world changes while the game is played; pings and HP are asked for more often than the rest.
if (typeof document !== 'undefined' && typeof window !== 'undefined') {
  setInterval(() => {
    if (typeof currentPage !== 'undefined' && currentPage === 'coop') loadPageData('coop', false);
  }, 5000);
  setInterval(async () => {
    if (typeof currentPage === 'undefined' || currentPage !== 'coop' || !coopData) return;
    const { pings, health, revision } = await invoke('get_coop_live');
    // Gear or stats changed: no need to wait for the slower refresh.
    if (revision !== coopRevision) {
      coopRevision = revision;
      await loadPageData('coop', false);
    }
    coopData.pings = pings;
    coopData.health = health;
    document.querySelectorAll('#coopList [data-ping]').forEach(el => {
      el.innerHTML = coopPingHtml(pings[el.dataset.ping]);
    });
    document.querySelectorAll('#coopList [data-health]').forEach(el => {
      el.innerHTML = coopHealthHtml(health[el.dataset.health]);
    });
  }, 1000);
}
