// What was said in co-op, one card for each session in a world.
let chatData = null;
let chatQuery = '';
let chatPage = 1;
let chatRemoveAsked = null;
const chatOpen = new Set();
const CHAT_PAGE_SIZE = 10;
// The channels the game was seen to use besides the world's own (0).
const CHAT_CHANNELS = { 11: 'Стигийский натиск' };

// Why the own account left, which closes a session.
const CHAT_QUITS = { kicked: 'хост исключил вас из мира', closed: 'хост завершил совместную игру', quit: 'вы покинули мир' };

const chatLocale = () => (window.AaruI18n?.lang === 'en' ? 'en-GB' : 'ru-RU');
const chatDate = secs => new Date(secs * 1000).toLocaleDateString(chatLocale(), { day: 'numeric', month: 'long', year: 'numeric' });
const chatTime = secs => new Date(secs * 1000).toLocaleTimeString(chatLocale(), { hour: '2-digit', minute: '2-digit', second: '2-digit' });
const chatName = (s, uid) => s.members[uid] || String(uid);

function chatMatches(session) {
  const needle = chatQuery.trim().toLowerCase();
  if (!needle) return true;
  return [...Object.entries(session.members).flat(), ...session.lines.map(l => l.said.text || '')]
    .join('\n').toLowerCase().includes(needle);
}

function chatSearch(value) {
  chatQuery = value;
  chatPage = 1;
  renderChatList();
}

function chatGo(page) {
  chatPage = page;
  renderChatList();
  document.getElementById('chatList')?.scrollIntoView({ block: 'start' });
}

function chatToggle(id, open) {
  if (open) chatOpen.add(id);
  else chatOpen.delete(id);
}

// Removing is asked for twice.
function chatRemove(id) {
  if (chatRemoveAsked !== id) {
    chatRemoveAsked = id;
    renderChatList();
    return;
  }
  chatRemoveAsked = null;
  invoke('remove_chat', { ids: [id] }).then(() => loadPageData('chat', true));
}

// The "@name" of a mention stands out, wherever in the message it is.
function chatTextHtml(session, line) {
  const text = line.said.text;
  const name = line.mention && session.members[line.mention];
  const at = name ? text.indexOf(`@${name}`) : -1;
  if (at < 0) return esc(text);
  const end = at + name.length + 1;
  return `${esc(text.slice(0, at))}<span class="ch-at">${esc(text.slice(at, end))}</span>${esc(text.slice(end))}`;
}

function chatLineHtml(session, line) {
  const own = line.uid === chatData.own;
  const who = `<strong class="ch-name${own ? ' ch-own' : ''}" translate="no">${esc(chatName(session, line.uid))}</strong>`;
  const time = `<span class="sub ch-time" translate="no">${chatTime(line.at)}</span>`;
  if (line.said === 'removed') {
    return `<div class="ch-line ch-notice">${time} ${who} <span class="sub">исключён хостом из мира</span></div>`;
  }
  if (line.said === 'joined' || line.said === 'left') {
    return `<div class="ch-line ch-notice">${time} ${who} <span class="sub">${line.said === 'joined' ? 'вошёл в мир' : 'вышел из мира'}</span></div>`;
  }
  const tag = line.channel ? `<span class="pill ch-channel">${CHAT_CHANNELS[line.channel] || `<span>Канал</span> ${line.channel}`}</span>` : '';
  const sticker = line.said.sticker;
  const what = sticker === undefined
    ? `<span class="ch-text" translate="no">${chatTextHtml(session, line)}</span>`
    : chatData.stickers[sticker]
      ? `<img class="ch-sticker" src="${iconUrl(chatData.stickers[sticker])}" alt="" loading="lazy" onerror="this.outerHTML='<span class=sub><span>стикер</span> #${sticker}</span>'" />`
      : `<span class="sub"><span>стикер</span> #${sticker}</span>`;
  if (line.said.rank !== undefined) {
    return `<div class="ch-line ch-notice">${time} ${who} <span class="sub">достиг ранга приключений</span> <strong translate="no">${line.said.rank}</strong></div>`;
  }
  if (CHAT_QUITS[line.said]) {
    return `<div class="ch-line ch-notice">${time} <span class="sub">${CHAT_QUITS[line.said]}</span></div>`;
  }
  const mine = line.mention && line.mention === chatData.own ? ' ch-mention' : '';
  return `<div class="ch-line${mine}">${time} ${tag} ${who} ${what}</div>`;
}

function chatSessionHtml(s) {
  const members = Object.keys(s.members).map(Number).filter(uid => uid !== chatData.own)
    .map(uid => `<span class="ch-member">${coopImage(chatData.pictures[uid], 'co-small')}<span translate="no">${esc(chatName(s, uid))}</span> <span class="sub">${uid}</span></span>`).join('');
  const said = s.lines.filter(l => l.said.text !== undefined || l.said.sticker !== undefined).length;
  // A search opens what it found.
  const open = chatOpen.has(s.id) || chatQuery.trim() || !s.ended;
  const asked = chatRemoveAsked === s.id;
  return `<div class="card co-card">
    <div class="co-head">
      <div class="home-main">
        <div class="pl-line"><strong translate="no">${chatDate(s.start)}</strong>
          <span class="sub" translate="no">${chatTime(s.start)} – ${chatTime(s.last)}</span>
          ${s.ended ? '' : '<span class="pl-online">идёт сейчас</span>'}
          <span class="sub"><span>сообщений:</span> ${said}</span></div>
        <div class="pl-line">${members}</div>
      </div>
      <div class="pl-side"><button class="btn btn-sm ${asked ? 'btn-danger' : 'btn-ghost'}" onclick="chatRemove(${s.id})">${asked ? 'Точно удалить?' : 'Удалить'}</button></div>
    </div>
    <details ${open ? 'open' : ''} ontoggle="chatToggle(${s.id}, this.open)">
      <summary class="sub"><span>Переписка</span></summary>
      <div class="ch-log">${s.lines.map(l => chatLineHtml(s, l)).join('')}</div>
    </details>
  </div>`;
}

function renderChatList() {
  const root = document.getElementById('chatList');
  if (!root || !chatData) return;
  // A log being read stays where it was.
  const scrolled = [...root.querySelectorAll('.ch-log')].map(el => el.scrollTop);
  const found = chatData.sessions.filter(chatMatches);
  const shown = Players.paged(found, chatPage, CHAT_PAGE_SIZE);
  chatPage = shown.page;
  const empty = chatData.sessions.length ? 'Ничего не найдено.'
    : 'Пока пусто. Сообщения совместной игры записываются, пока запущен захват.';
  root.innerHTML = `${pagerHtml(shown, 'chatGo')}
    ${shown.items.map(chatSessionHtml).join('') || `<div class="card"><div class="sub">${empty}</div></div>`}
    ${pagerHtml(shown, 'chatGo')}`;
  root.querySelectorAll('.ch-log').forEach((el, i) => { el.scrollTop = scrolled[i] || 0; });
}

function renderChat() {
  const root = document.getElementById('page-chat');
  if (!root || !chatData) return;
  root.innerHTML = `
    <div class="page-head">
      <div><div class="h1">Чат коопа</div>
      <div class="sub">Переписка в чужих и своих мирах, по сессиям. Личные сообщения сюда не попадают.</div></div>
    </div>
    <div class="card home-block"><label class="home-rate">Имя, UID или текст
      <input type="text" style="width:260px;" value="${esc(chatQuery)}" oninput="chatSearch(this.value)"></label></div>
    <div id="chatList"></div>`;
  renderChatList();
}

if (typeof document !== 'undefined') {
  setInterval(() => {
    if (typeof currentPage !== 'undefined' && currentPage === 'chat') loadPageData('chat', false);
  }, 2000);
}
