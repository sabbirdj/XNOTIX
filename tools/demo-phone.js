// A pretend phone with made-up notifications, to try or test the widget without an Android phone.
// Needs only Node.js. Start a test copy of the widget first, as the README shows, then:
//
//   node tools/demo-phone.js ABCDEFGHJKLMNPQR
//
// Type a command and press Enter: "new" sends another notification, "code" one with a one-time code,
// "three" several at once, "call" lets the phone ring, "answer" picks up there, "miss" ends the call,
// "drop" breaks the connection, "quit" ends it.

const crypto = require('crypto');
const net = require('net');
const readline = require('readline');
const zlib = require('zlib');

const PROTOCOL = 'xnotix-v3';
const CODE = process.argv[2];
const PORT = Number(process.argv[3] ?? 45999);
if (!/^[A-Z2-9]{16}$/.test(CODE ?? '')) {
  console.log('Usage: node tools/demo-phone.js <pairing code, 16 letters and numbers> [port, normally 45999]');
  process.exit(1);
}

// ---- Pictures ----

const SIZE = 144;

// Makes a PNG from a function that returns [red, green, blue, opacity] for a point between 0 and 1.
function picture(color) {
  const FINE = 4;
  const raw = Buffer.alloc((SIZE * 4 + 1) * SIZE);
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      const sum = [0, 0, 0, 0];
      for (let i = 0; i < FINE * FINE; i++) {
        const [r, g, b, a] = color((x + ((i % FINE) + 0.5) / FINE) / SIZE, (y + (Math.floor(i / FINE) + 0.5) / FINE) / SIZE);
        sum[0] += r * a;
        sum[1] += g * a;
        sum[2] += b * a;
        sum[3] += a;
      }
      const a = sum[3];
      raw.set(a ? [sum[0] / a, sum[1] / a, sum[2] / a, (255 * a) / (FINE * FINE)].map(Math.round) : [0, 0, 0, 0], y * (SIZE * 4 + 1) + 1 + x * 4);
    }
  }
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const out = Buffer.alloc(body.length + 8);
    out.writeUInt32BE(data.length, 0);
    body.copy(out, 4);
    out.writeUInt32BE(zlib.crc32(body), body.length + 4);
    return out;
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(SIZE, 0);
  head.writeUInt32BE(SIZE, 4);
  head.set([8, 6, 0, 0, 0], 8);
  return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), chunk('IHDR', head), chunk('IDAT', zlib.deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]).toString('base64');
}

const mix = (from, to, t) => from.map((v, i) => v + (to[i] - v) * t);
const box = (x, y, left, top, right, bottom, corner) => {
  const dx = Math.max(left + corner - x, x - right + corner, 0);
  const dy = Math.max(top + corner - y, y - bottom + corner, 0);
  return x >= left && x <= right && y >= top && y <= bottom && Math.hypot(dx, dy) <= corner;
};
const circle = (x, y, cx, cy, r) => Math.hypot(x - cx, y - cy) <= r;
const line = (x, y, ax, ay, bx, by, width) => {
  const t = Math.max(0, Math.min(1, ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax) ** 2 + (by - ay) ** 2)));
  return Math.hypot(x - ax - t * (bx - ax), y - ay - t * (by - ay)) <= width / 2;
};
const WHITE = [255, 255, 255, 1];
const app = (top, bottom, sign) => picture((x, y) => sign(x, y) ?? [...mix(top, bottom, y), 1]);

const icons = {
  messages: app([104, 222, 110], [40, 188, 70], (x, y) => {
    const bubble = Math.hypot((x - 0.5) / 0.31, (y - 0.46) / 0.25) <= 1 || (x < 0.42 && y > 0.6 && y < 0.77 && x > 0.26 + (y - 0.6) * 0.15 && line(x, y, 0.4, 0.62, 0.27, 0.76, 0.1));
    return bubble ? WHITE : undefined;
  }),
  mail: app([72, 170, 252], [20, 104, 236], (x, y) => {
    if (!box(x, y, 0.2, 0.29, 0.8, 0.71, 0.06)) return undefined;
    return line(x, y, 0.21, 0.32, 0.5, 0.54, 0.035) || line(x, y, 0.79, 0.32, 0.5, 0.54, 0.035) ? [34, 120, 240, 1] : WHITE;
  }),
  calendar: picture((x, y) => {
    if (y < 0.3) return [242, 72, 62, 1];
    const dot = [0.26, 0.42, 0.58, 0.74].some((cx) => [0.47, 0.63, 0.79].some((cy) => circle(x, y, cx, cy, 0.05)));
    if (circle(x, y, 0.58, 0.63, 0.085)) return [242, 72, 62, 1];
    return dot ? [176, 178, 186, 1] : [250, 250, 252, 1];
  }),
  weather: app([64, 150, 240], [132, 200, 252], (x, y) => {
    const cloud = circle(x, y, 0.4, 0.6, 0.14) || circle(x, y, 0.55, 0.53, 0.18) || circle(x, y, 0.69, 0.62, 0.12) || box(x, y, 0.38, 0.58, 0.7, 0.74, 0.07);
    if (cloud) return WHITE;
    return circle(x, y, 0.36, 0.38, 0.14) ? [255, 210, 64, 1] : undefined;
  }),
  music: app([252, 92, 120], [232, 40, 92], (x, y) => {
    const note = circle(x, y, 0.36, 0.69, 0.09) || circle(x, y, 0.64, 0.63, 0.09) || box(x, y, 0.4, 0.3, 0.45, 0.69, 0.01) || box(x, y, 0.68, 0.24, 0.73, 0.63, 0.01) || line(x, y, 0.42, 0.33, 0.71, 0.27, 0.1);
    return note ? WHITE : undefined;
  }),
  bank: app([88, 92, 220], [52, 52, 168], (x, y) => {
    const roof = y > 0.24 && y < 0.4 && Math.abs(x - 0.5) < (y - 0.24) * 1.9 + 0.02;
    const pillars = y > 0.45 && y < 0.65 && [0.28, 0.43, 0.57, 0.72].some((cx) => Math.abs(x - cx) < 0.035);
    return roof || pillars || box(x, y, 0.2, 0.69, 0.8, 0.76, 0.01) ? WHITE : undefined;
  }),
  phone: app([84, 214, 120], [28, 168, 76], (x, y) => {
    // A receiver: part of a ring, with the two ends that go to the ear and the mouth.
    const isBow = Math.abs(Math.hypot(x - 0.78, y - 0.22) - 0.47) < 0.06 && x < 0.66 && y > 0.34;
    const isEnd = line(x, y, 0.31, 0.3, 0.38, 0.39, 0.15) || line(x, y, 0.61, 0.62, 0.7, 0.69, 0.15);
    return isBow || isEnd ? WHITE : undefined;
  }),
};

// A person in front of a colored background. The widget cuts it into a circle.
const person = (top, bottom) =>
  picture((x, y) => (circle(x, y, 0.5, 0.4, 0.17) || Math.hypot((x - 0.5) / 0.32, (y - 0.94) / 0.32) <= 1 ? [255, 255, 255, 1] : [...mix(top, bottom, y), 1]));
const photos = {
  sam: person([122, 178, 255], [64, 104, 220]),
  family: person([255, 178, 120], [236, 102, 84]),
  lee: person([190, 150, 255], [122, 84, 214]),
  mina: person([120, 222, 200], [32, 160, 140]),
};

// ---- Notifications ----

const MINUTE = 60_000;
const started = Date.now();
const names = { messages: 'Messages', mail: 'Mail', calendar: 'Calendar', weather: 'Weather', music: 'Music', bank: 'Bank', phone: 'Phone' };

function notification(key, id, title, text, time, extra = {}) {
  return { type: 'posted', key, pkg: `demo.${id}`, app: names[id], title, text, time, group: id, clearable: true, ongoing: false, summary: false, alert: true, alertOnce: false, ...extra };
}

// Android sends a chat as one notification that repeats the messages before it.
function chat(key, title, photo, messages, extra = {}) {
  const last = messages[messages.length - 1];
  return notification(key, 'messages', title, last.text, last.time, { thread: key, conversation: '', photo: photos[photo], messages, ...extra });
}

const ago = (minutes) => started - minutes * MINUTE;
const says = (sender, text, minutes) => ({ sender, text, time: ago(minutes) });

const showing = new Map(
  [
    chat('sam', 'Sam', 'sam', [says('Sam', 'Hey!', 9), says('Sam', 'Found a good place near the station', 7), says('Sam', 'Are we still on for 7? 🍕', 2)]),
    chat('family', 'Family: Rafi', 'family', [says('Mina', 'Dinner is at eight', 30), says('Rafi', 'I can bring dessert 🍰', 26), says('Mina', 'Perfect, thank you', 25), says('Rafi', 'See you all there', 12)], { conversation: 'Family' }),
    notification('parcel', 'mail', 'Your parcel arrives tomorrow', 'Your order is on its way. The driver will call before delivery. You can change the time or the place until 8 PM today.', ago(22)),
    notification('review', 'calendar', 'Project review', 'Today, 4:00 – 4:30 PM', ago(48)),
    notification('rain', 'weather', 'Rain starts around 5 PM', 'Take an umbrella ☔', ago(70)),
    notification('mix', 'music', 'Evening mix', 'Playing on this phone', ago(3), { ongoing: true, clearable: false, alert: false }),
  ].map((x) => [x.key, x]),
);

const later = [
  () => chat('lee', 'Lee', 'lee', [{ sender: 'Lee', text: 'Dinner at 7? 🍕 I found a new place near the station', time: Date.now() }]),
  () => chat('mina', 'Mina', 'mina', [{ sender: 'Mina', text: 'The photos from Sunday are ready 📷', time: Date.now() }]),
  () => notification(`mail-${Date.now()}`, 'mail', 'Your tickets', 'Two tickets for Saturday, 8:30 PM. See you there!', Date.now()),
];
let next = 0;

// ---- Connection ----

let send = () => console.log('Not connected.');
let connection;

function connect() {
  const key = crypto.createHash('sha256').update(`${PROTOCOL}:${CODE}`).digest();
  let [received, session, sent, opened] = ['', '', 0, 0];
  connection = net.connect(PORT, '127.0.0.1');
  connection.on('error', (problem) => console.log(`Can't connect: ${problem.code}. Is the widget running with port ${PORT}?`));
  connection.on('close', () => setTimeout(connect, 2000));

  const seal = (message) => {
    const nonce = crypto.randomBytes(12);
    const cipher = crypto.createCipheriv('aes-256-gcm', key, nonce);
    cipher.setAAD(Buffer.from(`${PROTOCOL}:phone:${session}:${sent++}`));
    connection.write(Buffer.concat([nonce, cipher.update(JSON.stringify(message)), cipher.final(), cipher.getAuthTag()]).toString('base64') + '\n');
  };
  const open = (text) => {
    const data = Buffer.from(text, 'base64');
    const cipher = crypto.createDecipheriv('aes-256-gcm', key, data.subarray(0, 12));
    cipher.setAAD(Buffer.from(`${PROTOCOL}:pc:${session}:${opened++}`));
    cipher.setAuthTag(data.subarray(-16));
    return JSON.parse(Buffer.concat([cipher.update(data.subarray(12, -16)), cipher.final()]));
  };

  connection.on('data', (data) => {
    received += data;
    for (let end; (end = received.indexOf('\n')) >= 0; received = received.slice(end + 1)) {
      const text = received.slice(0, end);
      if (text === 'NO') {
        console.log('The widget has a different pairing code.');
        process.exit(1);
      }
      if (text.startsWith('HI ')) {
        const mine = crypto.randomBytes(16).toString('base64');
        connection.write(`HI ${mine}\n`);
        session = `${text.slice(3)}:${mine}`;
        seal({ type: 'hello', device: 'Demo phone', version: '1.2.4', test: false });
        continue;
      }
      const message = open(text);
      if (message.type === 'welcome') {
        console.log(`Connected to ${message.name}.`);
        send = seal;
        for (const [id, png] of Object.entries(icons)) send({ type: 'icon', pkg: `demo.${id}`, png });
        send({ type: 'sync', keys: [...showing.keys()] });
        for (const x of showing.values()) send({ ...x, initial: true });
      }
      if (message.type === 'dismiss') {
        for (const key of message.keys) {
          showing.delete(key);
          send({ type: 'removed', key });
          console.log(`Cleared on the PC: ${key}`);
        }
      }
      if (message.type === 'call' && showing.get(message.key)?.call) {
        console.log(`The PC says ${message.action}.`);
        if (message.action === 'decline') hangUp();
        if (message.action === 'silence') call({ silenced: true });
      }
    }
  });
}

function post(x) {
  showing.set(x.key, x);
  send(x);
}

// Like Android: the phone app's notification stays the same one from the first ring until the call ends.
function call(state = {}) {
  const time = showing.get('call')?.time ?? Date.now();
  post(notification('call', 'phone', 'Sam', 'Incoming call', time, { ongoing: true, clearable: false, photo: photos.sam, call: { decline: true, silenced: false, ...state } }));
}

function answer() {
  if (showing.has('call')) post(notification('call', 'phone', 'Sam', 'Ongoing call', Date.now(), { ongoing: true, clearable: false, photo: photos.sam }));
}

function hangUp() {
  if (showing.delete('call')) send({ type: 'removed', key: 'call' });
}

const commands = {
  new: () => post(later[next++ % later.length]()),
  code: () => post(notification('code', 'bank', 'Bank', 'Your code is 482913. It works for 5 minutes.', Date.now())),
  three: () => later.forEach((make) => post(make())),
  call: () => call(),
  answer,
  miss: () => {
    if (!showing.has('call')) return;
    hangUp();
    post(notification('missed', 'phone', 'Sam', 'Missed call', Date.now()));
  },
  drop: () => connection.destroy(),
  quit: () => process.exit(0),
};

const input = readline.createInterface({ input: process.stdin });
input.on('line', (text) => (commands[text.trim()] ?? (() => console.log(`Commands: ${Object.keys(commands).join(', ')}`)))());
connect();
