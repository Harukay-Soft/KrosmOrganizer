// Writes the interface's pictures (our own shapes) as SVG: `node draw.js`.
const fs = require('fs');
const path = require('path');
const sword = `<g><path d="M29 8 L32 3 L35 8 L35 40 L29 40 Z"/><path d="M20 40h24q2 0 2 2.5t-2 2.5H20q-2 0-2-2.5t2-2.5z"/><rect x="29.5" y="45" width="5" height="10" rx="1"/><circle cx="32" cy="58" r="4"/></g>`;
const circle = (x, y, r) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0Z`;
const box = (x, y, w, h, r) => `M${x + r} ${y}h${w - 2 * r}q${r} 0 ${r} ${r}v${h - 2 * r}q0 ${r} ${-r} ${r}h${-(w - 2 * r)}q${-r} 0 ${-r} ${-r}v${-(h - 2 * r)}q0 ${-r} ${r} ${-r}Z`;
const gear = () => {
  const pts = [];
  for (let i = 0; i < 8; i++) {
    for (const [at, r] of [[-17, 21], [-11, 29], [11, 29], [17, 21]]) {
      const a = ((i * 45 + at) * Math.PI) / 180;
      pts.push(`${(32 + r * Math.cos(a)).toFixed(2)} ${(32 + r * Math.sin(a)).toFixed(2)}`);
    }
  }
  return `<path fill-rule="evenodd" stroke="PAINT" stroke-width="3" stroke-linejoin="round" d="M${pts.join('L')}Z${circle(32, 32, 10)}"/>`;
};
const foot = `<path d="M10 2c6 0 9 6 9 12 0 5-2 7-2 11H4c0-5-3-8-3-13C1 6 4 2 10 2Z"/><path d="M4 29h13c0 6-2 9-6.500 9S4 35 4 29Z"/>`;
const glyphs = {
  mount: `<path fill-rule="evenodd" d="M11 60L9 40C5 17 17 4 32 4s27 13 23 36l-2 20H40l2-22c2-13-3-20-10-20s-12 7-10 20l2 22Z${circle(16, 46, 3)}${circle(16, 31, 3)}${circle(22, 16, 3)}${circle(48, 46, 3)}${circle(48, 31, 3)}${circle(42, 16, 3)}"/>`,
  combat: `<g transform="rotate(42 32 32)">${sword}</g><g transform="rotate(-42 32 32)">${sword}</g>`,
  message: `<path fill-rule="evenodd" d="M32 9C17.600 9 6 18.400 6 30c0 5.600 2.700 10.700 7.200 14.500L9.500 56l13.8-6.6c2.800.8 5.600 1.600 8.700 1.600 14.400 0 26-9.400 26-21S46.400 9 32 9Z${circle(20, 30, 4)}${circle(32, 30, 4)}${circle(44, 30, 4)}"/>`,
  group: `<g opacity=".6"><circle cx="43" cy="20" r="9"/><path d="M36 33c11-4 24 3 24 17H45c0-7-3-13-9-17Z"/></g><circle cx="24" cy="22" r="11"/><path d="M4 55c0-13 9-20 20-20s20 7 20 20c0 2-1 3-3 3H7c-2 0-3-1-3-3Z"/>`,
  trade: `<path d="M38 6l18 14-18 14v-8H10q-3 0-3-3v-6q0-3 3-3h28Z"/><path d="M26 30L8 44l18 14v-8h28q3 0 3-3v-6q0-3-3-3H26Z"/>`,
  craft: `<g transform="rotate(42 32 32)"><path d="M14 8h27q3 0 5 2l8 7q2 2 0 4l-8 4q-2 1-5 1H14q-3 0-3-3V11q0-3 3-3Z"/><rect x="27.500" y="28" width="9" height="32" rx="4"/></g>`,
  challenge: `<path d="M18 7h28v17c0 9-6 16-14 16s-14-7-14-16Z"/><path fill="none" stroke="PAINT" stroke-width="5" d="M18 13H9c0 11 4 16 11 17M46 13h9c0 11-4 16-11 17"/><path d="M29 39h6v9h-6z"/><path d="M20 48h24l3 10H17Z"/>`,
  perceptor: `<path fill-rule="evenodd" d="M32 4l23 8v18c0 15-10 25-23 30C19 55 9 45 9 30V12Zm0 8L16 17.500V30c0 10 6 18 16 22.500Z"/>`,
  scale: `<path fill-rule="evenodd" d="${circle(26, 26, 22)}${circle(26, 26, 15)}"/><path d="M23 17h6v6h6v6h-6v6h-6v-6h-6v-6h6z"/><path stroke="PAINT" stroke-width="9" stroke-linecap="round" d="M43 43l13 13"/>`,
  launch: `<g transform="rotate(45 32 32)"><path fill-rule="evenodd" d="M32 1c9 7 12 17 12 27v18H20V28C20 18 23 8 32 1Z${circle(32, 23, 6)}"/><path d="M17 31L8 44v10l9-6ZM47 31l9 13v10l-9-6Z"/><path d="M25 50h14l-7 13Z"/></g>`,
  shortcuts: `<path fill-rule="evenodd" d="${box(3, 13, 58, 38, 7)}${box(10, 20, 8, 8, 2)}${box(22, 20, 8, 8, 2)}${box(34, 20, 8, 8, 2)}${box(46, 20, 8, 8, 2)}${box(16, 36, 32, 8, 2)}"/>`,
  close: `<path fill="none" stroke="PAINT" stroke-width="7" stroke-linecap="round" d="M20 15a24 24 0 1 0 24 0M32 5v27"/>`,
  taskbar: `<path fill-rule="evenodd" d="${box(4, 8, 56, 48, 8)}${box(10, 14, 44, 27, 3)}${box(11, 45, 9, 6, 2)}${box(24, 45, 9, 6, 2)}"/>`,
  short_names: `<path fill-rule="evenodd" d="M7 8q0-3 3-3h22q3 0 5 2l21 21q4 4 0 8L38 58q-4 4-8 0L9 37q-2-2-2-5Z${circle(20, 18, 6)}"/>`,
  on_top: `<g transform="rotate(45 32 32)"><path d="M21 4h22v6l-4 3v14l9 8v6H16v-6l9-8V13l-4-3Z"/><path d="M29 40h6v16l-3 7-3-7Z"/></g>`,
  options: gear(),
  overlay: `<path fill-rule="evenodd" d="${box(3, 8, 58, 40, 7)}${box(9, 14, 46, 28, 3)}"/><rect x="34" y="19" width="16" height="11" rx="3"/><path d="M26 47h12l3 9H23Z"/><rect x="17" y="54" width="30" height="5" rx="2.500"/>`,
  move: `<g transform="translate(9 3) rotate(-10 10 20)">${foot}</g><g transform="translate(36 22) rotate(10 10 20) translate(20 0) scale(-1 1)">${foot}</g>`,
  book: `<path fill-rule="evenodd" d="M8 8C17 4 26 6 30 12V50C25 45 16 44 8 47Z${box(13, 18, 12, 4, 2)}${box(13, 29, 12, 4, 2)}"/><path fill-rule="evenodd" d="M56 8C47 4 38 6 34 12V50C39 45 48 44 56 47Z${box(39, 18, 12, 4, 2)}${box(39, 29, 12, 4, 2)}"/><path fill="none" stroke="PAINT" stroke-width="6" stroke-linecap="round" stroke-linejoin="round" d="M3 16V55C13 51 25 52 32 58C39 52 51 51 61 55V16"/>`,
  autofocus: `<path fill="none" stroke="PAINT" stroke-width="6" d="${circle(32, 32, 21)}"/><path fill="none" stroke="PAINT" stroke-width="6" stroke-linecap="round" d="M32 3v14M32 47v14M3 32h14M47 32h14"/><circle cx="32" cy="32" r="6"/>`,
  accept: `<path fill-rule="evenodd" d="${circle(32, 32, 28)}M16 33l7-7 6 6 13-14 7 7-20 21Z"/>`,
  autostart: `<path fill="none" stroke="PAINT" stroke-width="7" stroke-linecap="round" d="M55 32a23 23 0 1 1-8-17.500"/><path d="M38 7l18 4-9 15Z"/><path d="M25 21l18 11-18 11Z"/>`,
  eye: `<path fill-rule="evenodd" d="M2 32C10 18 20 11 32 11s22 7 30 21c-8 14-18 21-30 21S10 46 2 32Z${circle(32, 32, 14)}"/><circle cx="32" cy="32" r="8"/>`,
  eye_off: `<path fill-rule="evenodd" opacity=".55" d="M2 32C10 18 20 11 32 11s22 7 30 21c-8 14-18 21-30 21S10 46 2 32Z${circle(32, 32, 14)}"/><circle cx="32" cy="32" r="8" opacity=".55"/><path stroke="PAINT" stroke-width="8" stroke-linecap="round" d="M10 56L54 8"/>`,
  maximize: `<path fill="none" stroke="PAINT" stroke-width="7" stroke-linecap="round" stroke-linejoin="round" d="M7 20V7h13M44 7h13v13M57 44v13H44M20 57H7V44"/><rect x="20" y="20" width="24" height="24" rx="4"/>`,
  bell: `<path d="M32 4q5 0 5 6c10 2 15 10 15 20v10l6 9q1 4-3 4H9q-4 0-3-4l6-9V30c0-10 5-18 15-20q0-6 5-6Z"/><path d="M24 56h16q-2 7-8 7t-8-7Z"/>`,
  bell_quiet: `<g transform="translate(-6 8) scale(.88)"><path d="M32 4q5 0 5 6c10 2 15 10 15 20v10l6 9q1 4-3 4H9q-4 0-3-4l6-9V30c0-10 5-18 15-20q0-6 5-6Z"/><path d="M24 56h16q-2 7-8 7t-8-7Z"/></g><path fill="none" stroke="PAINT" stroke-width="5" stroke-linecap="round" stroke-linejoin="round" d="M45 3H60L46 18H61"/>`,
  motion: `<path fill="none" stroke="PAINT" stroke-width="6" stroke-linecap="round" d="M4 20h17M9 32h9M4 44h17"/><path fill-rule="evenodd" d="${circle(42, 32, 20)}M36 22l15 10-15 10Z"/>`,
  about: `<path fill-rule="evenodd" d="${circle(32, 32, 28)}${circle(32, 19, 5)}${box(27, 28, 10, 22, 4)}"/>`,
  // The overlay's two buttons: white, tinted by the app. Drawn as pictures so
  // they stay smooth at every size of the bar.
  overlay_open: `<path fill="none" stroke="WHITE" stroke-width="8" stroke-linecap="round" stroke-linejoin="round" d="M25 12H8V56H52V39M30 34L55 9M39 8H56V25"/>`,
  overlay_cross: `<path fill="none" stroke="WHITE" stroke-width="12" stroke-linecap="round" d="M15 15L49 49M49 15L15 49"/>`,
};
const svg = (body) => `<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="-2 -2 68 68"><defs><linearGradient id="g" x1="0" y1="0" x2="64" y2="64" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#8fe9ff"/><stop offset="1" stop-color="#d24fbb"/></linearGradient></defs><g fill="url(#g)">${body.replaceAll('PAINT', 'url(#g)').replaceAll('WHITE', '#fff')}</g></svg>\n`;
// Brings to the middle the shapes that lean to one side: between the middle of
// their box and their centre of weight, where the eye puts it.
const nudge = {
  combat: [0, -1.5], group: [0.8, -3.2], craft: [-3.6, 5.2], book: [0, -1.2],
  on_top: [-2.9, 2.9], launch: [3, -3], overlay: [0, -1.2],
};
for (const [name, by] of Object.entries(nudge)) glyphs[name] = `<g transform="translate(${by})">${glyphs[name]}</g>`;
for (const [name, body] of Object.entries(glyphs)) fs.writeFileSync(path.join(__dirname, `${name}.svg`), svg(body));
