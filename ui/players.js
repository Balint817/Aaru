// Other players: everyone the game has offered for co-op or found by UID, and friends.
// The first part only works on the data (scripts/test_players.js runs it), the rest draws the page.
const Players = (() => {
  const num = v => (v === '' || v === null || v === undefined || Number.isNaN(Number(v)) ? null : Number(v));
  const PLATFORMS = { 1: 'iOS', 2: 'Android', 3: 'ПК' };

  // Who is online changes, so it is only said for a while after the game told of it.
  const ONLINE_SECS = 600;
  const status = (player, now) => {
    if (!player.friend || !player.checked_at || now - player.checked_at > ONLINE_SECS) return null;
    return player.online ? 'online' : 'offline';
  };

  // After this long, someone from the co-op list is likely gone: they are kept, but not shown until
  // the game tells of them again.  Friends stay, as the game says whether they are online.
  const STALE_SECS = 3600;
  const lastSeen = player => Math.max(player.listed_at || 0, player.viewed_at || 0);
  const isStale = (player, now) => !player.friend && !(lastSeen(player) && now - lastSeen(player) <= STALE_SECS);

  // Month and day, from and to, either end open.  A range may run over the new year.
  function birthdayWithin(birthday, f) {
    const fromMonth = num(f.bornFromMonth);
    const toMonth = num(f.bornToMonth);
    if (!fromMonth && !toMonth) return true;
    if (!birthday) return false;
    const day = birthday[0] * 100 + birthday[1];
    const from = fromMonth ? fromMonth * 100 + (num(f.bornFromDay) || 1) : 101;
    const to = toMonth ? toMonth * 100 + (num(f.bornToDay) || 31) : 1231;
    return from <= to ? day >= from && day <= to : day >= from || day <= to;
  }

  function paged(list, page, size) {
    const pages = Math.max(1, Math.ceil(list.length / size));
    const at = Math.min(Math.max(1, page), pages);
    return { items: list.slice((at - 1) * size, at * size), page: at, pages };
  }

  function matches(player, f, now) {
    // `age`: those of the last hour unless asked for all, or for only the older ones.
    if (f.age !== 'all' && isStale(player, now) !== (f.age === 'old')) return false;
    if (!birthdayWithin(player.birthday, f)) return false;
    if (f.met && Boolean(player.met) !== (f.met === 'yes')) return false;
    if (f.profile && Boolean(player.profile) !== (f.profile === 'yes')) return false;
    const q = String(f.q || '').trim().toLowerCase();
    if (q && !`${player.name}\n${player.nickname || ''}\n${player.signature}\n${player.uid}\n${player.psn || ''}\n${player.gamertag || ''}`.toLowerCase().includes(q)) return false;
    const within = (value, min, max) => {
      const lo = num(min);
      const hi = num(max);
      return (lo === null || value >= lo) && (hi === null || value <= hi);
    };
    if (!within(player.uid, f.uidFrom, f.uidTo) || !within(player.ar, f.arMin, f.arMax) || !within(player.wl, f.wlMin, f.wlMax)) return false;
    if (num(f.seen) !== null && !(player.listed_at && now - player.listed_at <= num(f.seen) * 60)) return false;
    if (num(f.join) !== null && player.join !== num(f.join)) return false;
    if (f.world === 'alone' && player.in_world !== 1) return false;
    if (f.world === 'guests' && !(player.in_world > 1)) return false;
    if (f.platform === 'other' && (PLATFORMS[player.platform] || !player.platform)) return false;
    if (f.platform && f.platform !== 'other' && player.platform !== Number(f.platform)) return false;
    if (f.signature && Boolean(player.signature) !== (f.signature === 'yes')) return false;
    if (num(f.character) !== null && player.character !== num(f.character)) return false;
    if (f.notBlocked && player.blocks_you) return false;
    if (f.friends && Boolean(player.friend) !== (f.friends === 'yes')) return false;
    if (f.online && status(player, now) !== 'online') return false;
    if (f.account && !(player.psn || player.gamertag)) return false;
    if (num(f.showcase) !== null && !(player.showcase || []).some(c => c.avatar === num(f.showcase))) return false;
    return true;
  }

  function filter(players, f, now) {
    const value = {
      name: p => p.name.toLowerCase(), uid: p => p.uid, ar: p => p.ar, wl: p => p.wl, active: p => p.active_at || 0,
    }[f.sort] || lastSeen;
    // Names and UIDs go up, everything else down, unless turned round.
    const way = ((f.sort === 'name' || f.sort === 'uid') ? 1 : -1) * (f.reverse ? -1 : 1);
    return players
      .filter(player => matches(player, f, now))
      .sort((x, y) => {
        const a = value(x);
        const b = value(y);
        return (a < b ? -way : a > b ? way : 0) || x.uid - y.uid;
      });
  }

  // The game tells month and day only.
  const isBirthday = (player, date) => !!player.birthday
    && player.birthday[0] === date.getMonth() + 1 && player.birthday[1] === date.getDate();

  return { PLATFORMS, filter, matches, status, isBirthday, isStale, lastSeen, birthdayWithin, paged };
})();

if (typeof module !== 'undefined') module.exports = Players;

// ==================== PAGE ====================

const PLAYERS_PAGE_SIZE = 20;
const BORN_DEFAULTS = { bornFromMonth: '', bornFromDay: '', bornToMonth: '', bornToDay: '' };

function pagerHtml({ page, pages }, go) {
  if (pages <= 1) return '';
  const button = (to, text, off) => `<button class="btn btn-sm btn-ghost" onclick="${go}(${to})"${off ? ' disabled' : ''}>${text}</button>`;
  return `<div class="pl-pager">${button(1, '«', page === 1)}${button(page - 1, '‹', page === 1)}
    <span class="sub"><span>Стр.</span> ${page} / ${pages}</span>
    ${button(page + 1, '›', page === pages)}${button(pages, '»', page === pages)}</div>`;
}

// `set(key, value)` is the name of the function of the page that takes a filter over.
function birthdayFilterHtml(f, set) {
  const lang = window.AaruI18n?.lang === 'en' ? 'en-GB' : 'ru-RU';
  const months = Array.from({ length: 12 }, (_, i) => new Date(2000, i, 1).toLocaleDateString(lang, { month: 'short' }));
  const end = (label, month, day) => `<label class="home-rate">${label}
    <input type="number" min="1" max="31" style="width:52px;" value="${esc(f[day])}" oninput="${set}('${day}', this.value)">
    <select onchange="${set}('${month}', this.value)"><option value="">—</option>${months.map((name, i) =>
      `<option value="${i + 1}"${String(f[month]) === String(i + 1) ? ' selected' : ''} translate="no">${name}</option>`).join('')}</select></label>`;
  return end('ДР от', 'bornFromMonth', 'bornFromDay') + end('ДР до', 'bornToMonth', 'bornToDay');
}
const PLAYERS_DEFAULTS = {
  q: '', uidFrom: '', uidTo: '', arMin: '', arMax: '', wlMin: '', wlMax: '', seen: '', join: '', world: '',
  platform: '', signature: '', character: '', friends: '', online: false, showcase: '', notBlocked: false,
  sort: 'seen', reverse: false, account: false, age: '', met: '', profile: '', ...BORN_DEFAULTS,
};
// The block lists opened on the page, by UID of whose they are.
const playersBlocked = {};
let playersData = null;
let playersFilter = { ...PLAYERS_DEFAULTS };
let playersPage = 1;
let playersClearAsked = false;
let playersHiddenOpen = false;

let playersRemoveAsked = null;

// Removing is asked for twice.  What is removed is what was there at the first click.
function playersAskRemove(key, uids) {
  if (playersRemoveAsked?.key !== key) {
    playersRemoveAsked = { key, uids };
    renderPlayersList();
    return;
  }
  const chosen = playersRemoveAsked.uids;
  playersRemoveAsked = null;
  invoke('remove_players', { uids: chosen }).then(() => loadPageData('players', true));
}

const playersRemoveOne = uid => playersAskRemove(String(uid), [uid]);
const playersRemoveFound = () => playersAskRemove('found',
  Players.filter(playersData.players, playersFilter, Math.floor(Date.now() / 1000)).map(p => p.uid));

function playersRemoveButton(key, call, text) {
  const asked = playersRemoveAsked?.key === key;
  return `<button class="btn btn-sm ${asked ? 'btn-danger' : 'btn-ghost'}" onclick="${call}">${asked ? '<span>Точно удалить?</span>' : text}</button>`;
}

function playersSet(key, value) {
  playersFilter[key] = value;
  playersPage = 1;
  playersRemoveAsked = null;
  renderPlayersList();
}

function playersReset() {
  playersFilter = { ...PLAYERS_DEFAULTS };
  playersPage = 1;
  renderPlayers();
}

function playersGo(page) {
  playersPage = page;
  renderPlayersList();
  document.getElementById('playersList')?.scrollIntoView({ block: 'start' });
}

async function playersClear() {
  if (!playersClearAsked) {
    playersClearAsked = true;
    renderPlayers();
    setTimeout(() => { playersClearAsked = false; if (currentPage === 'players') renderPlayers(); }, 4000);
    return;
  }
  playersClearAsked = false;
  await invoke('clear_players');
  Object.keys(playersBlocked).forEach(uid => delete playersBlocked[uid]);
  await loadPageData('players', true);
}

async function playersHide(uid, minutes) {
  await invoke('hide_player', { uid, minutes });
  await loadPageData('players', false);
}

async function playersRestore(uid) {
  await invoke('restore_player', { uid });
  await loadPageData('players', false);
}

async function playersCopy(uid) {
  try {
    await navigator.clipboard.writeText(String(uid));
    showToast('UID скопирован', 'info');
  } catch (_) {
    showToast(String(uid), 'info');
  }
}

async function playersShowBlocked(uid) {
  if (playersBlocked[uid]) delete playersBlocked[uid];
  else playersBlocked[uid] = await invoke('get_blacklist', { uid });
  renderPlayersList();
}

async function playersCopyBlocked(uid) {
  const text = (playersBlocked[uid] || []).map(b => b.uid).join('\n');
  try {
    await navigator.clipboard.writeText(text);
    showToast('Список скопирован', 'info');
  } catch (_) {
    showToast(text, 'info');
  }
}

const playersXuidOpen = new Set();

function playersShowXuid(uid) {
  if (!playersXuidOpen.delete(uid)) playersXuidOpen.add(uid);
  renderPlayersList();
  if (typeof renderCoopList === 'function') renderCoopList();
}

// The console accounts, on both tabs.  The account number is shown once the gamertag is clicked,
// and copied when clicked itself.
function accountHtml(player) {
  const psn = player.psn ? `<span class="pill"><span translate="no">PSN: ${esc(player.psn)}</span></span>` : '';
  if (!player.gamertag) return psn;
  const open = playersXuidOpen.has(player.uid);
  let xbox = `<button class="pill pl-blocked-toggle" aria-expanded="${open}"${player.xuid ? ` onclick="playersShowXuid(${player.uid})"` : ' disabled'}><span translate="no">Xbox: ${esc(player.gamertag)}</span>${player.xuid ? (open ? ' ▴' : ' ▾') : ''}</button>`;
  if (open && player.xuid) xbox += `<button class="pill pl-blocked-uid" onclick="playersCopyXuid(${player.uid})"><span class="pl-uid" translate="no">${esc(player.xuid)}</span></button>`;
  return psn + xbox;
}

// What an opened profile told, on both tabs.
function profileChips(p) {
  const chips = [`<span>достижения:</span> ${p.achievements}`];
  if (p.abyss) chips.push(`<span>Бездна:</span> ${p.abyss[0]}-${p.abyss[1]}${p.abyss_stars ? ` · ${p.abyss_stars} ★` : ''}`);
  if (p.theater_act) chips.push(`<span>Театр, акт:</span> ${p.theater_act}${p.stella ? ` · <span>звёзды:</span> ${p.stella}` : ''}${p.arcana ? ` · <span>аркана:</span> ${p.arcana}` : ''}`);
  if (p.stygian) chips.push(`<span>Натиск, сложность:</span> ${p.stygian[0]} · ${p.stygian[1]} <span>с</span>`);
  chips.push(`<span>макс. дружба:</span> ${p.max_friendships}`);
  if (!p.details_shown) chips.push(`<span class="pl-warn">${p.constellations_shown ? 'скрыто всё, кроме созвездий' : 'детали персонажей скрыты'}</span>`);
  return chips;
}

async function playersCopyXuid(uid) {
  const text = (playersData?.players.find(p => p.uid === uid)?.xuid)
    || (typeof coopData !== 'undefined' && coopData?.visitors.find(v => v.player.uid === uid)?.player.xuid);
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    showToast('Номер аккаунта скопирован', 'info');
  } catch (_) {
    showToast(text, 'info');
  }
}

function playerBlockedHtml(player) {
  const list = playersBlocked[player.uid];
  if (!list) return '';
  const rows = list.map(b => `<button class="pill pl-blocked-uid" onclick="playersCopy(${b.uid})">
    <span class="pl-uid">${b.uid}</span>${b.name ? ` <span translate="no">${esc(b.name)}</span>` : ''}</button>`).join('');
  const body = list.length
    ? `${rows}<button class="btn btn-sm btn-ghost" onclick="playersCopyBlocked(${player.uid})">Копировать все</button>`
    : '<span class="sub">Список появится, когда игрок снова попадёт в список.</span>';
  return `<div class="pl-chips pl-blocked">${body}</div>`;
}

function playersAgo(at, now) {
  const secs = Math.max(0, now - at);
  if (secs < 60) return '<span>только что</span>';
  if (secs < 3600) return `${Math.floor(secs / 60)} <span>мин назад</span>`;
  if (secs < 86400) return `${Math.floor(secs / 3600)} <span>ч назад</span>`;
  return `${Math.floor(secs / 86400)} <span>д назад</span>`;
}

function playerRowHtml(player, now) {
  const picture = playersData.pictures[player.uid];
  const card = playersData.cards[player.namecard];
  const chips = [];
  const status = Players.status(player, now);
  if (player.friend) chips.push('<span>друг</span>');
  if (status === 'online') chips.push('<span class="pl-online">в сети</span>');
  if (status === 'offline') chips.push('<span>не в сети</span>');
  if (player.birthday) {
    const day = new Date(2000, player.birthday[0] - 1, player.birthday[1])
      .toLocaleDateString(window.AaruI18n?.lang === 'en' ? 'en-GB' : 'ru-RU', { day: 'numeric', month: 'long' });
    chips.push(Players.isBirthday(player, new Date(now * 1000))
      ? '<span class="pl-birthday">сегодня день рождения</span>'
      : `<span>день рождения:</span> <span translate="no">${day}</span>`);
  }
  if (player.join === 1) chips.push('<span>вход свободный</span>');
  if (player.join === 2) chips.push('<span>вход по запросу</span>');
  if (player.in_world) chips.push(`<span>в мире:</span> ${player.in_world}`);
  if (player.platform) chips.push(`<span>${Players.PLATFORMS[player.platform] || 'другая платформа'}</span>`);
  if (player.blocks_you) chips.push('<span class="pl-warn">вы в чёрном списке</span>');
  if (player.met) chips.push(`<span>встреч:</span> ${player.met.visits}`);
  if (player.profile) chips.push(...profileChips(player.profile));
  const blocked = player.blocked
    ? `<button class="pill pl-blocked-toggle" aria-expanded="${!!playersBlocked[player.uid]}" onclick="playersShowBlocked(${player.uid})"><span>в чёрном списке игрока:</span> ${player.blocked} ${playersBlocked[player.uid] ? '▴' : '▾'}</button>`
    : '';
  const showcase = (player.showcase || []).filter(c => playersData.characters[c.avatar])
    .map(c => `<span class="pl-shown"><span>${esc(playersData.characters[c.avatar])}</span> ${c.level} C${c.constellation}</span>`).join('');
  const image = (name, type) => `<img class="${type}" src="${iconUrl(name)}" loading="lazy" onerror="this.style.visibility='hidden'" />`;
  return `<div class="card pl-row">
    ${picture ? image(picture, 'pl-picture') : '<span class="pl-picture"></span>'}
    <div class="home-main">
      <div class="pl-line"><strong translate="no">${esc(player.name)}</strong>${player.nickname ? `<span class="sub" translate="no">(${esc(player.nickname)})</span>` : ''}<span class="pl-uid">${player.uid}</span><span class="sub">AR ${player.ar} · WL ${player.wl}</span></div>
      ${player.signature ? `<div class="sub" translate="no">${esc(player.signature)}</div>` : ''}
      <div class="pl-chips">${chips.map(c => `<span class="pill">${c}</span>`).join('')}${accountHtml(player)}${blocked}</div>
      ${playerBlockedHtml(player)}
      ${showcase ? `<div class="sub pl-showcase"><span>Витрина:</span> ${showcase}</div>` : ''}
    </div>
    ${card ? image(card, 'pl-card') : ''}
    <div class="pl-side">
      ${player.listed_at ? `<div class="sub">${playersAgo(player.listed_at, now)}</div>` : ''}
      ${player.viewed_at ? `<div class="sub"><span>профиль открыт:</span> ${playersAgo(player.viewed_at, now)}</div>` : ''}
      ${player.active_at ? `<div class="sub"><span>был в сети:</span> ${playersAgo(player.active_at, now)}</div>` : ''}
      <button class="btn btn-sm btn-primary" onclick="playersCopy(${player.uid})">Копировать UID</button>
      ${player.met ? `<button class="btn btn-sm btn-ghost" onclick="coopShow(${player.uid})">Показать в коопе</button>` : ''}
      ${playersRemoveButton(String(player.uid), `playersRemoveOne(${player.uid})`, '<span>Удалить</span>')}
      <div class="pl-hide">
        <button class="btn btn-sm btn-ghost" onclick="playersHide(${player.uid}, 10)">Скрыть на 10 минут</button>
        <button class="btn btn-sm btn-ghost" onclick="playersHide(${player.uid}, null)">Скрыть навсегда</button>
      </div>
    </div>
  </div>`;
}

function playersHiddenHtml(now) {
  const hidden = playersData.hidden;
  if (!hidden.length) return '';
  const rows = hidden.map(h => `<div class="pl-hidden-row">
    <span translate="no">${esc(h.name)}</span><span class="pl-uid">${h.uid}</span>
    <span class="sub">${h.until ? `<span>ещё</span> ${Math.max(1, Math.ceil((h.until - now) / 60))} <span>мин</span>` : '<span>навсегда</span>'}</span>
    <button class="btn btn-sm btn-ghost" onclick="playersRestore(${h.uid})">Вернуть</button>
  </div>`).join('');
  return `<details class="card pl-hidden" ${playersHiddenOpen ? 'open' : ''} ontoggle="playersHiddenOpen=this.open">
    <summary><span>Скрытые игроки</span> (${hidden.length})</summary>${rows}</details>`;
}

function renderPlayersList() {
  const root = document.getElementById('playersList');
  if (!root || !playersData) return;
  const now = Math.floor(Date.now() / 1000);
  const all = playersData.players;
  const found = Players.filter(all, playersFilter, now);
  const stale = all.filter(p => Players.isStale(p, now)).length;
  const shown = Players.paged(found, playersPage, PLAYERS_PAGE_SIZE);
  playersPage = shown.page;
  // With any filter set, all that it finds can be removed at once.
  const filtering = Object.keys(PLAYERS_DEFAULTS).some(k => k !== 'sort' && k !== 'reverse' && String(playersFilter[k]) !== String(PLAYERS_DEFAULTS[k]));
  const empty = all.length
    ? 'Никто не подходит под фильтры.'
    : 'Пока никого. Откройте в игре список совместной игры или друзей при запущенном захвате.';
  root.innerHTML = `
    ${playersHiddenHtml(now)}
    <div class="kicker"><span><span><span>Найдено</span> ${found.length} / ${playersFilter.age ? all.length : all.length - stale}</span>${stale && !playersFilter.age ? ` · <span>скрыто давно не виденных:</span> ${stale}` : ''}</span></div>
    ${filtering && found.length ? `<div class="pl-line">${playersRemoveButton('found', 'playersRemoveFound()', `<span>Удалить найденных:</span> ${found.length}`)}</div>` : ''}
    ${pagerHtml(shown, 'playersGo')}
    ${shown.items.map(p => playerRowHtml(p, now)).join('') || `<div class="card"><div class="sub">${empty}</div></div>`}
    ${pagerHtml(shown, 'playersGo')}`;
}

function renderPlayers() {
  const root = document.getElementById('page-players');
  if (!root || !playersData) return;
  const f = playersFilter;
  const input = (key, label, width = 90, type = 'number') => `<label class="home-rate">${label}
    <input type="${type}" style="width:${width}px;" value="${esc(f[key])}" oninput="playersSet('${key}', this.value)"></label>`;
  const select = (key, label, options) => `<label class="home-rate">${label}
    <select onchange="playersSet('${key}', this.value)">${options.map(([value, text]) =>
      `<option value="${value}"${String(f[key]) === String(value) ? ' selected' : ''}>${esc(text)}</option>`).join('')}</select></label>`;
  const byName = ids => [...new Set(ids)].filter(id => playersData.characters[id])
    .map(id => [id, playersData.characters[id]]).sort((a, b) => a[1].localeCompare(b[1]));
  const characters = byName(playersData.players.map(p => p.character));
  const shown = byName(playersData.players.flatMap(p => (p.showcase || []).map(c => c.avatar)));
  root.innerHTML = `
    <div class="page-head">
      <div><div class="h1">Игроки</div>
      <div class="sub">Игроки из списка совместной игры, поиска по UID, открытых профилей и друзья. Список растёт с каждым открытием.</div></div>
      <button class="btn btn-sm ${playersClearAsked ? 'btn-danger' : 'btn-ghost'}" onclick="playersClear()">${playersClearAsked ? 'Точно очистить?' : 'Очистить список'}</button>
    </div>
    <div class="card home-block">
      <div class="home-options">
        ${input('q', 'Имя, описание или UID', 180, 'text')}
        ${input('uidFrom', 'UID от', 110)} ${input('uidTo', 'UID до', 110)}
        ${input('arMin', 'AR от', 60)} ${input('arMax', 'AR до', 60)}
        ${input('wlMin', 'WL от', 50)} ${input('wlMax', 'WL до', 50)}
        ${select('age', 'Показывать', [['', 'замеченных за час'], ['all', 'всех'], ['old', 'только давних']])}
        ${select('seen', 'В списке', [['', 'неважно'], [10, 'за 10 минут']])}
        ${select('met', 'Были в мире', [['', 'неважно'], ['yes', 'были'], ['no', 'не были']])}
        ${select('profile', 'Профиль', [['', 'неважно'], ['yes', 'открывался'], ['no', 'не открывался']])}
        ${select('join', 'Вход в мир', [['', 'любой'], [1, 'свободный'], [2, 'по запросу']])}
        ${select('world', 'Гости в мире', [['', 'неважно'], ['alone', 'нет гостей'], ['guests', 'есть гости']])}
        ${select('platform', 'Платформа', [['', 'любая'], ['3', 'ПК'], ['2', 'Android'], ['1', 'iOS'], ['other', 'другая']])}
        ${select('signature', 'Описание', [['', 'неважно'], ['yes', 'имеется'], ['no', 'отсутствует']])}
        ${select('character', 'Персонаж на аватарке', [['', 'любой'], ...characters])}
        ${select('friends', 'Друзья', [['', 'неважно'], ['yes', 'только друзья'], ['no', 'без друзей']])}
        ${select('showcase', 'Персонаж в витрине друга', [['', 'любой'], ...shown])}
        ${birthdayFilterHtml(f, 'playersSet')}
        ${homeCheck(!!f.account, `playersSet('account', ${!f.account});renderPlayers()`, 'Только с PSN или Xbox')}
        ${homeCheck(!!f.online, `playersSet('online', ${!f.online});renderPlayers()`, 'Только друзья в сети')}
        ${homeCheck(!!f.notBlocked, `playersSet('notBlocked', ${!f.notBlocked});renderPlayers()`, 'Без тех, кто вас заблокировал')}
      </div>
      <div class="home-options" style="margin-top:14px;">
        ${select('sort', 'Сортировка', [['seen', 'по времени в списке'], ['active', 'по входу в игру'], ['name', 'по имени'], ['uid', 'по UID'], ['ar', 'по AR'], ['wl', 'по WL']])}
        ${homeCheck(!!f.reverse, `playersSet('reverse', ${!f.reverse});renderPlayers()`, 'В обратном порядке')}
        <button class="btn btn-sm btn-ghost" onclick="playersReset()">Сбросить фильтры</button>
      </div>
    </div>
    <div id="playersList"></div>`;
  renderPlayersList();
}

// The list grows while the co-op screen is open in the game, which the rest of the program doesn't announce.
if (typeof document !== 'undefined' && typeof window !== 'undefined') {
  setInterval(() => {
    if (typeof currentPage !== 'undefined' && currentPage === 'players') loadPageData('players', false);
  }, 4000);
}
