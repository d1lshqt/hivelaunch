'use strict';
// Hivelaunch stage-3 slice UI. All data from the backend is rendered with textContent;
// innerHTML is used only for the static pixel sprites from pixel.js.

const T = window.__TAURI__;
const DEMO = !T;
const invoke = DEMO ? demoInvoke : T.core.invoke;
const listen = DEMO ? demoListen : T.event.listen;

const $ = (id) => document.getElementById(id);
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

const S = {
  status: null,
  accounts: [],
  selected: new Set(),
  running: new Map(), // userId -> pid
  launching: new Set(),
  busy: false,
  queue: new Map(), // userId -> <li>
  accSig: '',
};

// ---------- toasts ----------
function toast(kind, title, text) {
  const t = el('div', 'toast ' + kind);
  t.setAttribute('role', kind === 'bad' ? 'alert' : 'status');
  t.append(el('b', null, title));
  if (text) t.append(el('span', null, text));
  $('toasts').append(t);
  setTimeout(() => t.remove(), kind === 'bad' ? 9000 : 6000);
}
const errText = (e) => (typeof e === 'string' ? e : (e && e.message) || String(e));

// ---------- status ----------
const NAME_STATE = {
  held: ['держим', 'st-held'],
  already_existed: ['уже занят: Roblox запущен?', 'st-bad'],
  busy: ['занят другим объектом', 'st-bad'],
  unsupported: ['только в Windows', 'st-bad'],
};

function pill(kind, text) {
  const p = el('span', 'pill ' + kind);
  p.append(el('i'), el('span', null, text));
  return p;
}

function renderGuard(g) {
  $('guard-text').textContent = g.ready
    ? 'Hivelaunch держит объекты одиночного запуска Roblox. Новые клиенты не будут закрывать старые, пока лаунчер открыт.'
    : 'Закройте все окна Roblox (и Bloxstrap в трее), затем нажмите «Повторить». До этого второй клиент закроет первый.';
  const ul = $('guard-names');
  ul.replaceChildren();
  for (const n of g.names) {
    const [label, cls] = NAME_STATE[n.state.state] || [n.state.state, 'st-bad'];
    const li = el('li');
    const code = n.state.code != null ? ' (код ' + n.state.code + ')' : '';
    li.append(el('span', null, n.name), el('span', cls, label + code));
    ul.append(li);
  }
  $('guard-retry').hidden = g.ready;
}

async function refreshStatus() {
  try {
    const s = await invoke('get_status');
    S.status = s;
    $('ver').textContent = 'v' + s.version + (DEMO ? ' · демо' : '');
    const pills = [];
    pills.push(s.guard.ready ? pill('ok', 'Многооконность активна') : pill('bad', 'Многооконность не активна'));
    pills.push(s.handler.found ? pill('ok', 'Клиент: ' + s.handler.kind) : pill('bad', 'Roblox не найден'));
    if (s.freeRamMb != null) {
      const gb = (s.freeRamMb / 1024).toFixed(1);
      pills.push(pill(s.freeRamMb < 1500 ? 'warn' : 'ok', 'RAM свободно ' + gb + ' ГБ'));
    }
    $('pills').replaceChildren(...pills);
    renderGuard(s.guard);
    updateLaunchButton();
  } catch (e) {
    toast('bad', 'Не удалось прочитать состояние', errText(e));
  }
}

$('guard-retry').addEventListener('click', async () => {
  const g = await invoke('guard_retry');
  if (S.status) S.status.guard = g;
  renderGuard(g);
  refreshStatus();
  toast(g.ready ? 'ok' : 'warn', g.ready ? 'Многооконность активна' : 'Всё ещё занято', g.ready ? '' : 'Проверьте, что в Диспетчере задач нет RobloxPlayerBeta.exe.');
});

// ---------- accounts ----------
function avatarNode(a) {
  const box = el('div', 'ava');
  const fallback = () => { box.innerHTML = avatar(a.name || String(a.userId)); };
  if (a.avatarUrl) {
    const img = el('img');
    img.alt = '';
    img.referrerPolicy = 'no-referrer';
    img.addEventListener('error', fallback, { once: true });
    img.src = a.avatarUrl;
    box.append(img);
  } else fallback();
  return box;
}

function renderAccounts(force) {
  const sig = JSON.stringify([S.accounts, [...S.selected], [...S.running], [...S.launching], S.busy]);
  if (!force && sig === S.accSig) return;
  S.accSig = sig;
  const ul = $('accounts');
  ul.replaceChildren();
  for (const a of S.accounts) {
    const pid = S.running.get(a.userId);
    const queued = S.launching.has(a.userId);
    const locked = pid != null || queued;
    if (locked) S.selected.delete(a.userId);
    const li = el('li', 'acc' + (S.selected.has(a.userId) ? ' sel' : ''));
    const cb = el('input');
    cb.type = 'checkbox';
    cb.checked = S.selected.has(a.userId);
    cb.disabled = locked || S.busy;
    cb.setAttribute('aria-label', 'Выбрать ' + a.displayName);
    cb.title = locked ? 'Аккаунт уже запущен: дважды запускать нельзя' : '';
    cb.addEventListener('change', () => {
      cb.checked ? S.selected.add(a.userId) : S.selected.delete(a.userId);
      renderAccounts(true);
      updateLaunchButton();
    });
    const info = el('div');
    info.append(el('div', 'nm', a.displayName), el('div', 'sub', '@' + a.name + ' · id ' + a.userId + ' · ' + a.cookieMask));
    const side = el('div', 'side');
    if (pid != null) side.append(el('span', 'badge run', 'в игре · PID ' + pid));
    else if (queued) side.append(el('span', 'badge q', 'в очереди'));
    const chk = el('button', 'btn sm ghost', 'Проверить');
    chk.addEventListener('click', () => checkAccount(a, chk));
    const del = el('button', 'btn sm ghost', 'Удалить');
    del.disabled = locked;
    del.addEventListener('click', () => removeAccount(a));
    side.append(chk, del);
    li.append(cb, avatarNode(a), info, side);
    ul.append(li);
  }
  $('acc-empty').hidden = S.accounts.length > 0;
  $('acc-count').textContent = S.accounts.length ? 'Всего ' + S.accounts.length + ', выбрано ' + S.selected.size : '';
  const free = S.accounts.filter((a) => !S.running.has(a.userId) && !S.launching.has(a.userId));
  $('select-all').checked = free.length > 0 && free.every((a) => S.selected.has(a.userId));
  $('select-all').disabled = S.busy || free.length === 0;
}

async function refreshAccounts() {
  try {
    S.accounts = await invoke('list_accounts');
    const ids = new Set(S.accounts.map((a) => a.userId));
    for (const id of [...S.selected]) if (!ids.has(id)) S.selected.delete(id);
    renderAccounts(true);
    updateLaunchButton();
  } catch (e) {
    toast('bad', 'Не удалось прочитать аккаунты', errText(e));
  }
}

$('select-all').addEventListener('change', (e) => {
  for (const a of S.accounts) {
    if (S.running.has(a.userId) || S.launching.has(a.userId)) continue;
    e.target.checked ? S.selected.add(a.userId) : S.selected.delete(a.userId);
  }
  renderAccounts(true);
  updateLaunchButton();
});

async function checkAccount(a, btn) {
  btn.disabled = true;
  btn.textContent = 'Проверяю…';
  try {
    await invoke('check_account', { userId: a.userId });
    toast('ok', a.displayName + ': cookie действителен');
    await refreshAccounts();
  } catch (e) {
    toast('bad', a.displayName + ': проверка не прошла', errText(e));
  } finally {
    btn.disabled = false;
    btn.textContent = 'Проверить';
  }
}

async function removeAccount(a) {
  if (!window.confirm('Удалить аккаунт ' + a.displayName + ' из Hivelaunch? Cookie будет стёрт с этого ПК.')) return;
  try {
    await invoke('remove_account', { userId: a.userId });
    S.selected.delete(a.userId);
    await refreshAccounts();
  } catch (e) {
    toast('bad', 'Не удалось удалить', errText(e));
  }
}

// ---------- add cookie dialog ----------
const dlg = $('add-dlg');
$('add-btn').addEventListener('click', () => {
  $('add-err').textContent = '';
  $('cookie-input').value = '';
  dlg.showModal();
  $('cookie-input').focus();
});
dlg.addEventListener('close', () => { $('cookie-input').value = ''; });
$('add-form').addEventListener('submit', async (e) => {
  if (!e.submitter || e.submitter.value !== 'ok') return;
  e.preventDefault();
  const input = $('cookie-input');
  const value = input.value;
  input.value = ''; // never keep the cookie in the page
  if (!value.trim()) {
    $('add-err').textContent = 'Вставьте значение cookie';
    return;
  }
  const btn = $('add-submit');
  btn.disabled = true;
  btn.textContent = 'Проверяю…';
  $('add-err').textContent = '';
  try {
    const acc = await invoke('import_cookie', { cookie: value });
    dlg.close();
    toast('ok', 'Аккаунт добавлен', acc.displayName + ' (@' + acc.name + ')');
    S.selected.add(acc.userId);
    await refreshAccounts();
  } catch (err) {
    $('add-err').textContent = errText(err);
  } finally {
    btn.disabled = false;
    btn.textContent = 'Проверить и добавить';
  }
});

// ---------- launch ----------
function plural(n, one, few, many) {
  const m10 = n % 10, m100 = n % 100;
  if (m10 === 1 && m100 !== 11) return one;
  if (m10 >= 2 && m10 <= 4 && (m100 < 12 || m100 > 14)) return few;
  return many;
}
function updateLaunchButton() {
  const n = S.selected.size;
  const ready = S.status && S.status.guard.ready && S.status.handler.found;
  const b = $('launch-btn');
  b.disabled = S.busy || n === 0 || !ready;
  b.textContent = n === 0 ? 'Выберите аккаунты' : 'Запустить ' + n + ' ' + plural(n, 'аккаунт', 'аккаунта', 'аккаунтов');
  b.title = !ready ? 'Сначала блок 01 должен быть зелёным и Roblox установлен' : '';
  $('cancel-btn').hidden = !S.busy;
}

const ACTIVE = new Set(['waiting', 'ticket', 'starting', 'process', 'ratelimit', 'warning']);
function queueItem(userId, name, index) {
  let li = S.queue.get(userId);
  if (!li) {
    li = el('li');
    li.append(el('span', 'ix', String(index + 1).padStart(2, '0')), el('span', 'nm', name), el('span', 'msg', 'в очереди'));
    S.queue.set(userId, li);
    $('queue').append(li);
  }
  return li;
}

function onProgress(p) {
  const li = queueItem(p.userId, p.name, p.index);
  li.className = p.step + (ACTIVE.has(p.step) ? ' active' : '');
  const msg = li.querySelector('.msg');
  msg.textContent = p.message;
  msg.classList.toggle('dots', ACTIVE.has(p.step) && p.step !== 'warning');
  if (p.step === 'running') {
    S.running.set(p.userId, p.pid);
    pollInstances();
  }
  if (p.step === 'failed') toast('bad', p.name + ': запуск не удался', p.message);
}

$('launch-btn').addEventListener('click', async () => {
  const target = $('target').value.trim();
  if (!target) {
    toast('warn', 'Куда заходим?', 'Укажите Place ID или ссылку на игру.');
    $('target').focus();
    return;
  }
  const ids = S.accounts.map((a) => a.userId).filter((id) => S.selected.has(id));
  const delay = Math.max(0, Math.min(120, parseInt($('delay').value, 10) || 0));
  S.queue.clear();
  $('queue').replaceChildren();
  ids.forEach((id, i) => {
    const a = S.accounts.find((x) => x.userId === id);
    queueItem(id, a ? a.name : String(id), i);
  });
  S.busy = true;
  ids.forEach((id) => S.launching.add(id));
  S.selected.clear();
  renderAccounts(true);
  updateLaunchButton();
  try {
    const job = $('job').value.trim();
    const sum = await invoke('launch_accounts', { req: { userIds: ids, target, jobId: job || null, delaySecs: delay } });
    const kind = sum.failed ? (sum.launched ? 'warn' : 'bad') : 'ok';
    toast(kind, 'Очередь завершена', 'Запущено ' + sum.launched + ', ошибок ' + sum.failed + ', отменено ' + sum.skipped + '.');
  } catch (e) {
    $('queue').replaceChildren();
    S.queue.clear();
    toast('bad', 'Запуск не начат', errText(e));
  } finally {
    S.busy = false;
    ids.forEach((id) => S.launching.delete(id));
    await pollInstances();
    renderAccounts(true);
    updateLaunchButton();
  }
});
$('cancel-btn').addEventListener('click', () => invoke('cancel_launch'));

// ---------- instances ----------
function fmtUptime(s) {
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = s % 60;
  return (h ? h + ':' : '') + String(m).padStart(h ? 2 : 1, '0') + ':' + String(x).padStart(2, '0');
}

async function pollInstances() {
  let r;
  try { r = await invoke('list_instances'); } catch (e) { return; }
  S.running = new Map(r.items.map((i) => [i.userId, i.pid]));
  if (!S.busy) S.launching = new Set(r.launching);
  const tb = $('instances');
  tb.replaceChildren();
  for (const i of r.items) {
    const tr = el('tr');
    const close = el('button', 'btn sm danger', 'Закрыть');
    close.addEventListener('click', async () => {
      try { await invoke('close_instance', { userId: i.userId }); pollInstances(); }
      catch (e) { toast('bad', 'Не удалось закрыть', errText(e)); }
    });
    const tdBtn = el('td', 'r');
    tdBtn.append(close);
    tr.append(el('td', null, i.name), el('td', 'r', String(i.pid)), el('td', 'r', fmtUptime(i.uptimeSecs)), tdBtn);
    tb.append(tr);
  }
  $('inst-count').textContent = String(r.items.length);
  $('inst-empty').hidden = r.items.length > 0;
  for (const ev of r.events) toast(ev.includes('изменил защиту') ? 'bad' : 'warn', 'Клиент закрылся', ev);
  renderAccounts(false);
}

// ---------- journal ----------
async function refreshLog() {
  try {
    const lines = await invoke('read_journal');
    const pre = $('log');
    const atBottom = pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 8;
    pre.textContent = lines.join('\n');
    if (atBottom) pre.scrollTop = pre.scrollHeight;
  } catch (e) { /* journal is best-effort */ }
}

async function copyText(text) {
  try { await navigator.clipboard.writeText(text); return true; } catch (e) {
    const ta = el('textarea');
    ta.value = text;
    document.body.append(ta);
    ta.select();
    const ok = document.execCommand('copy');
    ta.remove();
    return ok;
  }
}

$('log-copy').addEventListener('click', async () => {
  await refreshStatus();
  await refreshLog();
  const s = S.status;
  const head = s ? [
    'Hivelaunch v' + s.version,
    'Многооконность: ' + (s.guard.ready ? 'активна' : 'НЕ активна') + ' ' + s.guard.names.map((n) => n.name + '=' + n.state.state).join(', '),
    'Клиент: ' + s.handler.kind,
    'RAM: ' + s.freeRamMb + ' / ' + s.totalRamMb + ' МБ',
    'Экземпляров: ' + S.running.size,
    '---',
  ].join('\n') : '';
  const ok = await copyText(head + '\n' + $('log').textContent);
  toast(ok ? 'ok' : 'bad', ok ? 'Журнал скопирован' : 'Не удалось скопировать', ok ? 'В нём нет cookie и тикетов. Вставьте его в чат с разработчиком.' : 'Выделите текст журнала вручную.');
});
$('log-dir').addEventListener('click', async () => {
  try { await invoke('open_data_dir'); } catch (e) { toast('warn', 'Папка данных', errText(e)); }
});

// ---------- boot ----------
(async function boot() {
  $('logo-bee').innerHTML = bee('bee-logo');
  $('empty-bee').innerHTML = bee('bee-empty');
  await listen('launch-progress', (e) => onProgress(e.payload));
  await refreshStatus();
  await refreshAccounts();
  await pollInstances();
  await refreshLog();
  setInterval(pollInstances, 2000);
  setInterval(refreshLog, 3000);
  setInterval(refreshStatus, 15000);
})();

// ---------- demo backend (browser preview only; never used inside the app) ----------
function demoInvoke(cmd, args) {
  const D = (window.__demo = window.__demo || {
    t0: Date.now(),
    accounts: [
      { userId: 1001, name: 'buzz_main', displayName: 'Бзз', avatarUrl: null, cookieMask: '_|WARNING…a1f3' },
      { userId: 1002, name: 'hive_alt', displayName: 'Сота', avatarUrl: null, cookieMask: '_|WARNING…9c20' },
      { userId: 1003, name: 'teal_runner', displayName: 'Бирюза', avatarUrl: null, cookieMask: '_|WARNING…77be' },
    ],
    running: [{ userId: 1001, name: 'buzz_main', pid: 14232, started: Date.now() - 754000 }],
    log: ['2026-12-07 18:30:01Z INFO  Hivelaunch 0.1.0 запускается', '2026-12-07 18:30:01Z INFO  Многооконность: ready=true [ROBLOX_singletonEvent=Held, ROBLOX_singletonMutex=Held]', '2026-12-07 18:30:01Z INFO  Обработчик roblox-player: Bloxstrap', '2026-12-07 18:31:12Z INFO  buzz_main: клиент запущен, PID 14232'],
  });
  const ok = (v) => Promise.resolve(v);
  switch (cmd) {
    case 'get_status':
      return ok({ version: '0.1.0', guard: { ready: true, names: [{ name: 'ROBLOX_singletonEvent', state: { state: 'held' } }, { name: 'ROBLOX_singletonMutex', state: { state: 'held' } }] }, handler: { found: true, kind: 'Bloxstrap', command: null }, freeRamMb: 9420, totalRamMb: 16310, maxInstances: 6, dataDir: 'C:\\Users\\you\\AppData\\Roaming\\Hivelaunch' });
    case 'guard_retry': return demoInvoke('get_status').then((s) => s.guard);
    case 'list_accounts': return ok(D.accounts.slice());
    case 'list_instances':
      return ok({ items: D.running.map((r) => ({ userId: r.userId, name: r.name, pid: r.pid, uptimeSecs: Math.floor((Date.now() - r.started) / 1000) })), launching: [], events: [] });
    case 'read_journal': return ok(D.log.slice());
    case 'check_account': return ok(D.accounts.find((a) => a.userId === args.userId));
    case 'import_cookie': return Promise.reject('В демо-режиме аккаунты не добавляются');
    case 'remove_account': D.accounts = D.accounts.filter((a) => a.userId !== args.userId); return ok(null);
    case 'close_instance': D.running = D.running.filter((r) => r.userId !== args.userId); return ok(null);
    case 'cancel_launch': return ok(null);
    case 'open_data_dir': return Promise.reject('В демо-режиме папки нет');
    case 'launch_accounts': {
      const ids = args.req.userIds;
      return new Promise((resolve) => {
        let i = 0;
        const step = () => {
          if (i >= ids.length) return resolve({ launched: ids.length, failed: 0, skipped: 0 });
          const a = D.accounts.find((x) => x.userId === ids[i]);
          const base = { userId: a.userId, name: a.name, index: i, total: ids.length, pid: null };
          window.__demoCb && window.__demoCb({ payload: { ...base, step: 'ticket', message: 'Получаю тикет входа' } });
          setTimeout(() => {
            const pid = 15000 + Math.floor(Math.random() * 9000);
            D.running.push({ userId: a.userId, name: a.name, pid, started: Date.now() });
            window.__demoCb && window.__demoCb({ payload: { ...base, step: 'running', message: 'Запущен, PID ' + pid, pid } });
            i++;
            setTimeout(step, 600);
          }, 900);
        };
        step();
      });
    }
    default: return Promise.reject('demo: ' + cmd);
  }
}
function demoListen(_name, cb) { window.__demoCb = cb; return Promise.resolve(() => {}); }
