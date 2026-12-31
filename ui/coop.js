// Those met in co-op: the characters they brought, what their profiles told, and their pings.
// The first part only works on the data (scripts/test_players.js runs it), the rest draws the page.
const Coop = (() => {
  // Those whose name the game has not told are kept, but not shown.
  const named = visitors => visitors.filter(v => v.player.name);
  // `born` is the test of a birthday against the range asked for.
  function filter(visitors, q, born = () => true) {
    const needle = String(q || '').trim().toLowerCase();
    return named(visitors).filter(v => born(v.profile?.birthday) && [v.player.name, v.player.uid, v.player.signature,
      ...v.characters.map(c => c.name), ...v.showcase.map(c => c.name)].join('\n').toLowerCase().includes(needle));
  }
  const pingClass = ms => (ms < 80 ? 'good' : ms < 180 ? 'fair' : 'bad');
  return { filter, named, pingClass };
})();

if (typeof module !== 'undefined') module.exports = Coop;

let coopData = null;
let coopQuery = '';
let coopPage = 1;
const COOP_PAGE_SIZE = 10;
const coopBorn = { bornFromMonth: '', bornFromDay: '', bornToMonth: '', bornToDay: '' };

function coopSet(key, value) {
  if (key === 'q') coopQuery = value;
  else coopBorn[key] = value;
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

const coopFound = () => Coop.filter(coopData.visitors, coopQuery, birthday => Players.birthdayWithin(birthday, coopBorn));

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
let coopRemoveAsked = null;
const coopOpen = new Set();

const coopImage = (name, type) => (name
  ? `<img class="${type}" src="${iconUrl(name)}" loading="lazy" onerror="this.style.visibility='hidden'" />`
  : `<span class="${type}"></span>`);

const coopDate = secs => new Date(secs * 1000)
  .toLocaleDateString(window.AaruI18n?.lang === 'en' ? 'en-GB' : 'ru-RU', { day: 'numeric', month: 'long', year: 'numeric' });

const coopHealthHtml = hp => (hp ? `<span>HP сейчас:</span> ${Math.round(hp[0])} / ${Math.round(hp[1])}` : '');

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
      <div class="sub">${c.from_profile ? '<span>Характеристики из профиля</span>' : '<span>Характеристики в мире, с учётом бонусов отряда</span>'}
        ${c.friendship ? ` · <span>дружба:</span> ${c.friendship}` : ''} · <span>записано:</span> <span translate="no">${coopDate(c.seen_at)}</span></div>
    </details>
  </div>`;
}

function coopProfileHtml(v) {
  const p = v.profile;
  if (!p) return '<div class="sub">Откройте профиль этого игрока в меню совместной игры, чтобы дополнить запись.</div>';
  const chips = [];
  chips.push(`<span>достижения:</span> ${p.achievements}`);
  if (p.abyss) chips.push(`<span>Бездна:</span> ${p.abyss[0]}-${p.abyss[1]}${p.abyss_stars ? ` · ${p.abyss_stars} ★` : ''}`);
  if (p.theater_act) chips.push(`<span>Театр, акт:</span> ${p.theater_act}${p.stella ? ` · <span>звёзды:</span> ${p.stella}` : ''}${p.arcana ? ` · <span>аркана:</span> ${p.arcana}` : ''}`);
  if (p.stygian) chips.push(`<span>Натиск, сложность:</span> ${p.stygian[0]} · ${p.stygian[1]} <span>с</span>`);
  chips.push(`<span>макс. дружба:</span> ${p.max_friendships}`);
  if (p.birthday) {
    const day = new Date(2000, p.birthday[0] - 1, p.birthday[1])
      .toLocaleDateString(window.AaruI18n?.lang === 'en' ? 'en-GB' : 'ru-RU', { day: 'numeric', month: 'long' });
    chips.push(`<span>день рождения:</span> <span translate="no">${day}</span>`);
  }
  if (!p.details_shown) chips.push(`<span class="pl-warn">${p.constellations_shown ? 'скрыто всё, кроме созвездий' : 'детали персонажей скрыты'}</span>`);
  return `<div class="pl-chips">${chips.map(c => `<span class="pill">${c}</span>`).join('')}</div>`;
}

function coopVisitorHtml(v, pings, now) {
  const player = v.player;
  const here = pings[player.uid] !== undefined;
  const shown = v.showcase.map(c => `<div class="co-shown">${coopImage(c.icon, 'co-small')}
    <span><span translate="no">${esc(c.name)}</span> <span class="sub">Lv ${c.level} · C${c.constellation ?? '?'}</span></span></div>`).join('');
  return `<div class="card co-card">
    <div class="co-head">
      ${coopImage(v.picture, 'pl-picture')}
      <div class="home-main">
        <div class="pl-line"><strong translate="no">${esc(player.name || '?')}</strong><span class="pl-uid">${player.uid}</span>
          ${player.ar ? `<span class="sub">AR ${player.ar} · WL ${player.wl}</span>` : ''}
          ${player.platform ? `<span class="sub">${Players.PLATFORMS[player.platform] || 'другая платформа'}</span>` : ''}</div>
        ${player.signature ? `<div class="sub" translate="no">${esc(player.signature)}</div>` : ''}
        <div class="sub">${here ? '<span class="pl-online">сейчас в мире</span>' : `<span>был в мире:</span> ${playersAgo(v.last_seen, now)}`}
          <span data-ping="${player.uid}">${coopPingHtml(pings[player.uid])}</span>
          · <span>встреч:</span> ${v.visits} · <span>впервые:</span> <span translate="no">${coopDate(v.first_seen)}</span></div>
      </div>
      <div class="pl-side">
        <button class="btn btn-sm btn-primary" onclick="playersCopy(${player.uid})">Копировать UID</button>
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
  const filtering = coopQuery.trim() || coopBorn.bornFromMonth || coopBorn.bornToMonth;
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
  root.innerHTML = `
    <div class="page-head">
      <div><div class="h1">Кооп</div>
      <div class="sub">Все, кто был с вами в одном мире: их персонажи, данные профиля и пинг.</div></div>
      <button class="btn btn-sm ${coopClearAsked ? 'btn-danger' : 'btn-ghost'}" onclick="coopClear()">${coopClearAsked ? 'Точно очистить?' : 'Очистить историю'}</button>
    </div>
    <div class="card home-block"><div class="home-options"><label class="home-rate">Игрок, UID или персонаж
      <input type="text" style="width:220px;" value="${esc(coopQuery)}" oninput="coopSet('q', this.value)"></label>
      ${birthdayFilterHtml(coopBorn, 'coopSet')}</div></div>
    <div id="coopList"></div>`;
  renderCoopList();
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
    const { pings, health } = await invoke('get_coop_live');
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
