/* global document, fetch, window, matchMedia, setTimeout */
const $ = (id) => document.getElementById(id);
const headers = { 'x-demo': '1' };

const dark = matchMedia('(prefers-color-scheme: dark)');
const followTheme = () =>
  (document.documentElement.dataset.theme = dark.matches ? 'dark' : 'light');
dark.addEventListener('change', followTheme);
followTheme();

async function ask(command) {
  $('problem').textContent = '';
  const body = JSON.stringify(command);
  const answer = await (await fetch('/do', { method: 'POST', headers, body })).json();
  if (answer.problem) $('problem').textContent = answer.problem;
  return answer;
}

const reach = {
  direct: 'connected',
  relayed: 'connected through a relay',
  offline: 'not connected',
};

function status({ online, paired }) {
  if (!online) return 'Offline';
  return paired ? `Paired with ${paired.name}, ${reach[paired.reach]}` : 'Not paired';
}

let view = { online: false, paired: null, nearby: [], received: -1 };

function draw(next) {
  if (next.received !== view.received) $('clipboard').value = next.clipboard;
  view = next;
  const { online, paired, code, nearby, events } = view;
  $('status').textContent = status(view);
  $('network').textContent = online ? 'Go offline' : 'Go online';
  $('pairing').hidden = !online || paired !== null;
  $('forget').hidden = !online || paired === null;
  $('copy').disabled = !online;

  const left = code ? Math.ceil((code.expiresAt - Date.now()) / 1000) : 0;
  const works = left > 0;
  $('code').textContent = works ? `${code.text.slice(0, 3)} ${code.text.slice(3)}` : '';
  $('code-time').textContent = works
    ? `Works for ${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`
    : 'No code is showing. Chippy lists this laptop only while one is.';
  $('nearby').textContent = nearby.length
    ? `Found ${nearby[0].name}, which is showing a code.`
    : 'No laptop is showing a code yet.';

  $('events').replaceChildren(
    ...events.map(({ at, text }) => {
      const row = document.createElement('li');
      const time = document.createElement('span');
      time.className = 'meta';
      time.textContent = new Date(at).toLocaleTimeString();
      row.append(time, text);
      return row;
    }),
  );
}

async function follow() {
  try {
    draw(await (await fetch('/state', { headers })).json());
  } catch {
    $('status').textContent = 'The demo has stopped';
  }
  setTimeout(follow, 200);
}

$('network').onclick = () => ask({ do: 'network', on: !view.online });
$('new-code').onclick = () => ask({ do: 'show-code' });
$('forget').onclick = async () => {
  await ask({ do: 'forget' });
  await ask({ do: 'show-code' });
};
$('copy').onclick = () => ask({ do: 'copy', text: $('clipboard').value });
$('type-code').onsubmit = (event) => {
  event.preventDefault();
  const code = $('their-code').value.replace(/[\s-]/g, '').toUpperCase();
  if (view.nearby.length) void ask({ do: 'type-code', id: view.nearby[0].id, code });
  else $('problem').textContent = 'Open “Add a laptop” in Chippy first';
};
$('use-invitation').onsubmit = (event) => {
  event.preventDefault();
  void ask({ do: 'use-invitation', invitation: $('invitation').value });
};
$('make-invitation').onclick = async () => {
  const { invitation } = await ask({ do: 'make-invitation' });
  if (!invitation) return;
  $('my-invitation').value = invitation;
  $('my-invitation').select();
  await window.navigator.clipboard.writeText(invitation).catch(() => {});
};

await follow();
if (view.online && !view.paired && !view.code) await ask({ do: 'show-code' });
