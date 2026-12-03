import { Viewer } from './viewer3d.js';

const $ = s => document.querySelector(s);
const $$ = s => [...document.querySelectorAll(s)];
const state = { manifest: null, tab: 'media', media: 'video', filter: '' };
const fmtSize = n => n >= 1e6 ? (n / 1e6).toFixed(1) + ' MB' : n >= 1e3 ? (n / 1e3).toFixed(1) + ' KB' : n + ' B';
const fmtTime = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
const store = { get(k) { try { return localStorage.getItem(k); } catch { return null; } }, set(k, v) { try { localStorage.setItem(k, v); } catch {} } };
const el = (tag, attrs = {}, ...kids) => { const e = document.createElement(tag); for (const [k, v] of Object.entries(attrs)) k === 'class' ? e.className = v : e.setAttribute(k, v); e.append(...kids); return e; };

function matches(it) {
  const f = state.filter.trim().toLowerCase();
  if (!f) return true;
  return [String(it.id).padStart(4, '0'), it.kind, fmtSize(it.size), it.key?.toString(16)].some(s => String(s).toLowerCase().includes(f));
}
const byKind = k => state.manifest.items.filter(i => i.kind === k && matches(i));

function setTab(t) {
  state.tab = t; store.set('tab', t);
  $$('.tabs button').forEach(b => b.setAttribute('aria-selected', b.dataset.tab === t));
  $$('.tab').forEach(s => s.classList.toggle('on', s.id === 'tab-' + t));
  selectDemo?.setActive(t === 'select');
  menuDemo?.setActive(t === 'menu');
  theaterDemo?.setActive(t === 'theater');
  render();
}

function render() {
  if (!state.manifest) return;
  ({ models: renderModels, stages: renderStages, media: renderMedia, raw: renderRaw, select: renderSelect, menu: renderMenu, theater: renderTheater })[state.tab]();
}

let modelViewer, stageViewer;
function renderList(listEl, items, viewerGetter, empty) {
  listEl.replaceChildren();
  if (!items.length) { listEl.append(el('div', { class: 'empty' }, empty)); return; }
  for (const it of items) {
    const row = el('div', { class: 'row' }, el('span', {}, it.name || `#${String(it.id).padStart(4, '0')}`), el('small', {}, it.triangles ? `${it.triangles} tris` : fmtSize(it.size)));
    row.onclick = async () => {
      $$('.row.on').forEach(r => r.classList.remove('on')); row.classList.add('on');
      const glb = it.files.find(f => f.endsWith('.glb'));
      $('#status').textContent = `Loading ${glb}...`;
      const names = await viewerGetter().load(glb, { stage: glb.startsWith('stages/'), camera: it.camera });
      if (it.camera) {
        $('#status').textContent = `${it.name}: start camera ${it.camera.source}`; showStageInfo(it);
        const n = await viewerGetter().loadStageObjects(state.manifest.stage_objects?.[it.id]);
        if (n) $('#status').textContent += `; ${n} animated people`;
        $('[data-sopt=cheer]').hidden = !(viewerGetter().crowd || []).some(c => c.o.cheer?.length);
        const fb = $('[data-sopt=flyby]'); fb.hidden = !state.manifest.stage_objects?.[it.id]?.flyby; fb.textContent = 'Fly-through'; fb.dataset.url = state.manifest.stage_objects?.[it.id]?.flyby || '';
        viewerGetter().setObjects($('[data-sopt=objects]').checked);
        const areas = it.camera.areas || [];
        viewerGetter().fighterSpots = (stageArea != null && areas.length ? areas[stageArea % areas.length] : null) || it.camera.fighters || null;
        stageArea = null;
        viewerGetter().setStageLight(state.manifest.stage_objects?.[it.id]?.light);
        viewerGetter().stageIndex = (it.id - 995 - (state.manifest.entry_shift || 0)) / 4; viewerGetter().uiUrl = state.manifest.menu?.fight || null; viewerGetter().menuDoc = state.manifest.menu || null;
        viewerGetter().songUrl = n => state.manifest.items.find(i => i.id === 277 + (state.manifest.entry_shift || 0))?.clips?.find(c => c.file?.endsWith(`song_${String(n).padStart(2, '0')}.ogg`))?.file;
        stageSound(it.id);
        if ($('[data-sopt=p1]').value !== '' || $('[data-sopt=p2]').value !== '') await $('[data-sopt=p1]').onchange();
        return;
      }
      $('#status').textContent = `${glb}: ${it.bones ?? '?'} bones, ${it.vertices ?? '?'} vertices, ${it.triangles ?? '?'} triangles, ${it.materials ?? '?'} materials, ${names.length} animations`;
      const sel = $('[data-opt=anim]');
      sel.replaceChildren(el('option', { value: '' }, 'No animation'), ...names.map(n => el('option', { value: n }, n)));
    };
    listEl.append(row);
  }
}
const modelsOf = key => state.manifest.items.filter(matches).flatMap(it => (it[key] || []).map(m => ({ ...m, id: it.id, size: it.size,
  name: m.name ? `${m.name} (#${String(it.id).padStart(4, '0')})` : `#${String(it.id).padStart(4, '0')} / ${m.section ?? ''}`, files: [m.file] })));
// Characters are stored as two consecutive entries (e.g. #0322 and #0323) holding
// up to three models: same mesh with different textures = colour variants,
// different mesh = another costume. Group them into one row per character.
function characterGroups() {
  // one row per character: models sharing a skeleton (manifest `character`)
  const models = modelsOf('models').sort((a, b) => a.id - b.id || a.section - b.section);
  const byChar = new Map();
  for (const m of models) {
    const key = m.character ?? m.id;
    if (!byChar.has(key)) byChar.set(key, { firstId: key, name: m.character_name, models: [] });
    byChar.get(key).models.push(m);
  }
  const groups = [...byChar.values()];
  for (const g of groups) {
    const costumes = [...new Set(g.models.map(m => m.mesh))];
    const colours = {};
    for (const m of g.models) {
      const c = costumes.indexOf(m.mesh);
      colours[c] = (colours[c] || 0) + 1;
      m.variant = `#${String(m.id).padStart(4, '0')}: costume ${String.fromCharCode(65 + c)}, colour ${colours[c]}`;
    }
  }
  return groups.sort((a, b) => (a.name ? 0 : 1) - (b.name ? 0 : 1) || a.firstId - b.firstId);
}
// Each fighter's own motion bank: DATA.BIN stores every character as a block
// [small entry, motion bank, model, model, voice, voice], so the bank is the
// nearest bank entry just before the model entry (Paul: 321 -> 322 / 323).
function ownBank(entry) {
  const byId = new Map(state.manifest.items.map(it => [it.id, it]));
  for (let e = entry - 1; e >= entry - 4; e--) {
    const mb = byId.get(e)?.motion_bank;
    if (mb) return mb.replace(/^motions\//, '');
  }
  return null;
}
// Force slots hold copies of another fighter's model: use that fighter's own moves.
function bankFor(m) {
  const copy = /^Force slot: (.+) copy$/.exec(m.character_name || '');
  if (copy) {
    for (const it of state.manifest.items) for (const mo of it.models || [])
      if (mo.character_name === copy[1] && mo.mesh === m.mesh) return ownBank(it.id);
  }
  return ownBank(m.id);
}
// Move sets shared between fighters (research_data: motion-by-motion comparison of the banks)
const SHARED_MOVES = { 'Eddy Gordo': 'Christie Monteiro (293 of 298 motions)', 'Christie Monteiro': 'Eddy Gordo (293 of 298 motions)',
  'Miharu Hirano': 'Ling Xiaoyu (same motions)', 'Kuma': 'Panda (same bank)', 'Panda': 'Kuma (same bank)' };
// The fighter's move list (small entry 320 + 6s) names the common-bank slots it uses; map them
// to clip names (motion_NNNN = Nth distinct motion of the bank, see motions/<bank>.json).
const bankIndex = new Map();
// the move list (small entry 320 + 6s) of the fighter, following Force-slot copies to their source
function handsListFor(m) {
  if (m.slot == null) return null;
  const byId = new Map(state.manifest.items.map(it => [it.id, it]));
  let slot = m.slot;
  const copy = /^Force slot: (.+) copy$/.exec(m.character_name || '');
  if (copy) for (const it of state.manifest.items) for (const mo of it.models || []) if (mo.character_name === copy[1] && mo.mesh === m.mesh && mo.slot != null) slot = mo.slot;
  return byId.get(320 + 6 * slot)?.moves?.hands || null;
}
// Stage music (song from table 0x31abf0; STATUE: random from its pool) and ambient sounds, when "Sound" is on.
function stageSound(id) {
  state.currentStage = id;
  if (!stageViewer || !$('[data-sopt=sound]').checked) return;
  const doc = state.manifest.stage_objects?.[id]?.sound;
  if (!doc) { stageViewer.stopSound(); return; }
  const pool = doc.music?.random_pool, n = doc.music?.song ?? (pool?.length ? pool[Math.floor(Math.random() * pool.length)] : null);
  const clip = n == null ? null : state.manifest.items.flatMap(i => i.clips || []).find(c => c.song === n);
  stageViewer.startSound(doc, clip ? { file: clip.file, loop_start: clip.loop_start, loop_end: clip.loop_end } : null);
  $('#status').textContent += clip ? ` | music: ${clip.name}` : '';
}
// Move-list entry (320 + 6s) of a model's slot, following Force-slot copies to the fighter they copy.
function moveSlotOf(m) {
  let slot = m.slot;
  const copy = /^Force slot: (.+) copy$/.exec(m.character_name || '');
  if (copy) for (const it of state.manifest.items) for (const mo of it.models || []) if (mo.character_name === copy[1] && mo.mesh === m.mesh && mo.slot != null) slot = mo.slot;
  return slot;
}
function roundsOf(m) {
  if (m.slot == null) return null;
  return state.manifest.items.find(it => it.id === 320 + 6 * moveSlotOf(m))?.moves?.rounds || null;
}
async function slotClips(bank) {
  if (!bankIndex.has(bank)) bankIndex.set(bank, fetch(`motions/${bank}.json`).then(r => r.json()));
  const idx = await bankIndex.get(bank);
  const map = new Map();
  for (const mo of idx.motions) for (const sl of mo.slots) map.set(sl, `motion_${String(mo.index).padStart(4, '0')}`);
  return map;
}
// What the stage viewer needs to stage a fighter: model, both motion banks and the round chains.
async function fighterSpec(m) {
  const rounds = roundsOf(m); if (!rounds) return null;
  const own = bankFor(m), common = state.manifest.items.find(it => it.id === 19)?.motion_bank?.replace(/^motions\//, '');
  if (!own || !common) return null;
  const ms = moveSlotOf(m), byId = new Map(state.manifest.items.map(it => [it.id, it]));
  return { name: (m.character_name || '').replace(/^Force slot: (.+) copy$/, '$1'), url: m.file, rounds, slot: ms,
    cams: byId.get(321 + 6 * ms)?.cameras || null, lines: byId.get(320 + 6 * ms)?.moves?.lines || null,
    banks: { own: { glb: `motions/${own}.glb`, clips: await slotClips(own) }, common: { glb: `motions/${common}.glb`, clips: await slotClips(common) } } };
}
async function sharedFor(m) {
  if (m.slot == null) return null;
  const byId = new Map(state.manifest.items.map(it => [it.id, it]));
  let slot = m.slot;
  const copy = /^Force slot: (.+) copy$/.exec(m.character_name || '');
  if (copy) for (const it of state.manifest.items) for (const mo of it.models || []) if (mo.character_name === copy[1] && mo.mesh === m.mesh && mo.slot != null) slot = mo.slot;
  const moves = byId.get(320 + 6 * slot)?.moves;
  const bank = byId.get(19)?.motion_bank?.replace(/^motions\//, '');
  if (!moves?.common?.length || !bank) return null;
  if (!bankIndex.has(bank)) bankIndex.set(bank, fetch(`motions/${bank}.json`).then(r => r.json()));
  const idx = await bankIndex.get(bank);
  const bySlot = new Map();
  for (const mo of idx.motions) for (const sl of mo.slots) bySlot.set(sl, `motion_${String(mo.index).padStart(4, '0')}`);
  const keep = new Set(moves.common.map(sl => bySlot.get(sl)).filter(Boolean));
  return { bank, keep };
}
function loadModel(m) {
  return (async () => {
    $('#status').textContent = `Loading ${m.file}...`;
    await modelViewer.load(m.file);
    const name = bankFor(m);
    const bank = $('[data-opt=bank]'), anim = $('[data-opt=anim]');
    let info = (state.manifest.motion_banks || []).find(b => b.name === name);
    bank.replaceChildren(el('option', { value: name || '' }, name ? `Own moves (${info?.motions ?? '?'})` : 'No motion bank'));
    anim.replaceChildren(el('option', { value: '' }, 'No animation'));
    let moves = '';
    if (name) {
      const clips = await modelViewer.loadClips(`motions/${name}.glb`);
      anim.append(el('optgroup', { label: 'Own bank' }, ...clips.map(n => el('option', { value: n }, n))));
      moves = `, ${clips.length} own motions`;
    }
    // hand poses of this fighter's bank (motions/<bank>.hands.json)
    const handSel = $('[data-opt=hands]');
    handSel.replaceChildren(el('option', { value: '' }, 'Hands: game default'));
    const hands = name ? await fetch(`motions/${name}.hands.json`).then(r => r.ok ? r.json() : null).catch(() => null) : null;
    modelViewer.setHands(hands);
    if (hands) handSel.append(...hands.poses.map((_, i) => el('option', { value: i }, `Hands: pose ${i}`)));
    // per-clip hand timelines from this fighter's move list (moves.hands: "own:k" / "common:n")
    const timelines = {};
    const ml = handsListFor(m);
    if (ml) {
      const commonBank = new Map(state.manifest.items.map(it => [it.id, it])).get(19)?.motion_bank?.replace(/^motions\//, '');
      for (const [bank, kind, prefix] of [[name, 'own', 'motion_'], [commonBank, 'common', 'shared_']]) {
        if (!bank) continue;
        if (!bankIndex.has(bank)) bankIndex.set(bank, fetch(`motions/${bank}.json`).then(r => r.json()));
        const idx = await bankIndex.get(bank);
        for (const mo of idx.motions) for (const sl of mo.slots) {
          const ev = ml[`${kind}:${sl}`]; const clip = `${prefix}${String(mo.index).padStart(4, '0')}`;
          if (ev && !timelines[clip]) timelines[clip] = ev;
        }
      }
    }
    modelViewer.setHandTimelines(timelines);
    // shared motions from the common bank (entry 19) that this fighter's move list uses
    const shared = await sharedFor(m);
    if (shared) {
      const all = await modelViewer.loadClips(`motions/${shared.bank}.glb`, { keep: shared.keep, prefix: 'shared_', append: true });
      const names = all.filter(n => n.startsWith('shared_'));
      anim.append(el('optgroup', { label: 'Shared bank (entry 19)' }, ...names.map(n => el('option', { value: n }, n))));
      moves += `, ${names.length} shared motions`;
      info = { ...(info || {}), shared: names.length };
    }
    $('#status').textContent = `${m.name} (${m.variant}): ${m.bones} bones, ${m.vertices} vertices, ${m.triangles} triangles${moves}`;
    showModelInfo(m, name, info);
  })();
}
// Stage card: which effects are estimated rather than read from the game data.
function showStageInfo(it) {
  const box = $('#stage-info');
  const est = stageViewer?.root?.userData?.ps2_estimates || [];
  box.replaceChildren(
    el('h2', {}, it.name || 'Stage'),
    el('dl', {}, el('dt', {}, 'Camera'), el('dd', {}, it.camera?.source || '-')),
    est.length ? el('p', { class: 'note' }, 'Estimated (not in the stage data):') : el('p', { class: 'note' }, 'Everything shown comes from the stage data.'),
    ...(est.length ? [el('ul', {}, ...est.map(e => el('li', {}, e)))] : []));
  box.hidden = false;
}
// Who is who: the game's character slot table (see README "Who is who"). Slot s owns DATA.BIN
// entries 320 + 6s .. 325 + 6s = small, motion bank, model A, model B, voice, voice.
function showModelInfo(m, bank, bankInfo) {
  const box = $('#model-info');
  const pad = n => `#${String(n).padStart(4, '0')}`;
  // fighters whose own slot bank is this same move set
  const byId = new Map(state.manifest.items.map(it => [it.id, it]));
  const sharing = new Set();
  for (const it of state.manifest.items) for (const mo of it.models || []) {
    const b = byId.get(mo.bank_entry)?.motion_bank?.replace(/^motions\//, '');
    if (b && b === bank && mo.character_name && mo.character_name !== m.character_name && !/slot/i.test(mo.character_name)) sharing.add(mo.character_name);
  }
  const notes = [];
  if (/^Force slot/.test(m.character_name || '')) notes.push('The game gives this slot to Force, but its files are byte-identical copies of another fighter\'s model; there is no Force model on the disc.');
  if (/^Placeholder/.test(m.character_name || '')) notes.push('Listed under Paul in the slot table, but it holds a placeholder (mannequin or empty model), not a fighter.');
  if (bankInfo?.shared) notes.push(`Moves come from two banks, as in the game: the fighter's own bank and the ${bankInfo.shared} motions its move list uses from the common bank (entry 19).`);
  if (SHARED_MOVES[m.character_name]) sharing.add(SHARED_MOVES[m.character_name]);
  if (/^Force slot: .+ copy$/.test(m.character_name || '')) notes.push('Plays the moves of the fighter it copies.');
  if (sharing.size) notes.push(`Same move set as: ${[...sharing].join(', ')}.`);
  const s = m.slot;
  // the entry the moves come from: the fighter's own slot bank, or the copied fighter's
  let bankEntry = m.bank_entry;
  if (byId.get(bankEntry)?.motion_bank?.replace(/^motions\//, '') !== bank) {
    bankEntry = null;
    for (const it of state.manifest.items) for (const mo of it.models || [])
      if (bankEntry == null && mo.bank_entry != null && !/slot/i.test(mo.character_name || '') && byId.get(mo.bank_entry)?.motion_bank?.replace(/^motions\//, '') === bank) bankEntry = mo.bank_entry;
  }
  box.replaceChildren(
    el('h2', {}, m.character_name || 'Unknown character'),
    el('dl', {},
      el('dt', {}, 'Roster'), el('dd', {}, m.roster != null ? `#${m.roster}` : '-'),
      el('dt', {}, 'Slot'), el('dd', {}, s != null ? `${s} (costume ${m.costume ?? '?'})` : '-'),
      el('dt', {}, 'Model'), el('dd', {}, `${pad(m.id)} section ${m.section}`),
      el('dt', {}, 'Moves'), el('dd', {}, bank ? `${bankEntry != null ? pad(bankEntry) + ', ' : ''}${bankInfo ? bankInfo.motions + ' motions' : bank}${bankInfo?.shared ? ` + #0019, ${bankInfo.shared} shared` : ''}` : 'none'),
      el('dt', {}, 'Voices'), el('dd', {}, s != null ? `${pad(324 + 6 * s)}, ${pad(325 + 6 * s)}` : '-')),
    el('div', { class: 'tag' }, 'Source: game slot table (0x30e100), cross-checked with captures, name plates and renders'),
    ...notes.map(n => el('p', { class: 'note' }, n)));
  box.hidden = false;
}
function renderModels() {
  modelViewer ??= new Viewer($('#model-view'));
  window.__modelViewer = modelViewer; // used by the headless tests
  const list = $('#model-list'); list.replaceChildren();
  const groups = characterGroups();
  if (!groups.length) { list.append(el('div', { class: 'empty' }, 'No character models found. Run the converter with the models stage.')); return; }
  const sel = $('[data-opt=variant]');
  for (const g of groups) {
    const label = g.name || `Character #${String(g.firstId).padStart(4, '0')}`;
    const info = g.models.length > 1 ? `${g.models.length} variants` : `${g.models[0].triangles} tris`;
    const row = el('div', { class: 'row' }, el('span', {}, label), el('small', {}, info));
    row.onclick = () => {
      $$('.row.on').forEach(r => r.classList.remove('on')); row.classList.add('on');
      sel.replaceChildren(...g.models.map((m, i) => el('option', { value: i }, m.variant)));
      sel.onchange = () => loadModel(g.models[+sel.value]);
      loadModel(g.models[0]);
    };
    list.append(row);
  }
}
function renderStages() {
  if (!stageViewer) {
    stageViewer = new Viewer($('#stage-view'));
    window.__stageViewer = stageViewer; // used by the headless tests
    stageViewer.onFlySpeed = v => { $('#fly-speed').textContent = v.toFixed(v < 10 ? 1 : 0); };
    if (store.get('fly')) { $('[data-sopt=fly]').checked = true; stageViewer.setFly(true); $('#fly-hint').hidden = false; }
  }
  renderList($('#stage-list'), modelsOf('stages'), () => stageViewer, 'No stages found. Run the converter with the stages stage.');
  // fighters that have round data (intro / stance / win poses from their move list's round dispatcher)
  for (const key of ['p1', 'p2']) {
    const sel = $(`[data-sopt=${key}]`);
    if (sel.options.length > 1) continue;
    characterGroups().forEach((g, i) => { const m = g.models[0]; if (roundsOf(m)) sel.append(el('option', { value: i }, m.character_name || g.name)); });
  }
}

// only one sound or video plays at a time
document.addEventListener('play', e => { for (const m of document.querySelectorAll('audio, video')) if (m !== e.target) m.pause(); }, true);
// FMV owners, the game's cut point and its subtitles (movies.rs, ui/movies.json)
let movies = null;
async function loadMovies() {
  if (movies) return movies;
  const url = state.manifest?.menu?.movies;
  movies = new Map();
  if (url) try { for (const m of await (await fetch(url)).json()) movies.set(m.entry, m); } catch { /* no movie table */ }
  return movies;
}
function renderMedia() {
  if (state.media === 'video' && !movies) { loadMovies().then(renderMedia); return; }
  $$('.subtabs button').forEach(b => b.classList.toggle('on', b.dataset.media === state.media));
  const grid = $('#media-grid'); grid.replaceChildren();
  const kind = { video: 'video', audio: 'adpcm', images: 'image' }[state.media];
  if (kind === 'image') return renderImages(grid);
  const items = byKind(kind);
  if (!items.length) { grid.append(el('div', { class: 'empty' }, state.media === 'images' ? 'No images converted yet. Texture and menu image export arrives with Phase 2.' : 'Nothing here. Run the converter with this stage enabled.')); return; }
  // audio: what each entry is (slot table voices, stage block sounds, music streams), grouped
  const cats = kind === 'adpcm' ? audioCategories() : null;
  if (cats) items.sort((a, b) => cats.get(a.id).order - cats.get(b.id).order || a.id - b.id);
  if (kind === 'video' && movies?.size) grid.append(el('h3', { class: 'group' }, 'Movies: the opening plays at boot, the endings after a Story mode clear (subtitles are drawn by the game, shown here as captions)'));
  let lastGroup = null;
  for (const it of items) {
    const id = String(it.id).padStart(4, '0');
    const cat = cats?.get(it.id);
    if (cat && cat.group !== lastGroup) { lastGroup = cat.group; grid.append(el('h3', { class: 'group' }, cat.group)); }
    let media;
    if (kind === 'video') {
      // thumbnail; click opens the player
      const poster = it.files.find(f => f.endsWith('.jpg')) || '';
      media = el('button', { class: 'thumb', 'aria-label': `Play video #${id}` }, el('img', { src: poster, alt: `Video #${id}`, loading: 'lazy' }),
        el('span', { class: 'play', 'aria-hidden': 'true' }), it.duration ? el('span', { class: 'dur' }, fmtTime(it.duration)) : '');
      const idx = items.indexOf(it);
      media.onclick = () => openPlayer(items, idx);
    } else if (kind === 'adpcm') {
      media = el('audio', { controls: '', preload: 'none', src: it.files.find(f => f.endsWith('.ogg')) || it.files[0] || '' });
    } else {
      media = el('img', { src: it.files[0], alt: `Image ${id}`, loading: 'lazy' });
    }
    const info = kind === 'video' ? [it.duration ? fmtTime(it.duration) : '', fmtSize(it.size)].filter(Boolean).join(', ') : kind === 'adpcm' && it.layout ? `${it.layout.channels === 2 ? 'stereo' : 'mono'} ${it.rate} Hz ${fmtTime(it.duration)}` : fmtSize(it.size);
    const note = it.note ? ` (${it.note})` : '';
    const links = el('small', {}, ...it.files.flatMap(f => [el('a', { href: f, download: '' }, f.split('.').pop()), ' ']));
    if (it.clips?.length) {
      const det = el('details', {}, el('summary', {}, it.clips[0]?.name ? `${it.clips.length} songs` : `${it.clips.length} clips`));
      det.addEventListener('toggle', () => {
        if (!det.open || det.dataset.loaded) return;
        det.dataset.loaded = '1';
        det.append(...it.clips.map((c, n) => el('div', { class: 'clip' }, el('small', {}, c.name ? `${c.name} (${fmtTime(c.duration)}${c.loop_start != null ? `, loops from ${fmtTime(c.loop_start)}` : ''})` : `${n} (${c.duration.toFixed(1)}s)`), el('audio', { controls: '', preload: 'none', src: c.file }))));
      }, { once: false });
      links.append(det);
    }
    const mv = kind === 'video' ? movies?.get(it.id) : null;
    const title = cat ? `${cat.title} (#${id})` : mv ? `${mv.label} (#${id})` : `#${id}`;
    grid.append(el('div', { class: 'card' }, media, el('div', { class: 'meta' }, el('strong', {}, title), el('small', {}, info + note), links)));
  }
}

// Video player: large view of one FMV with previous / next and keyboard control.
function openPlayer(items, i) {
  let dlg = $('#player');
  if (!dlg) {
    dlg = el('dialog', { id: 'player', class: 'player' });
    document.body.append(dlg);
    dlg.addEventListener('close', () => dlg.querySelector('video')?.pause());
    dlg.addEventListener('click', e => { if (e.target === dlg) dlg.close(); });
    dlg.addEventListener('keydown', e => {
      if (e.key === 'ArrowRight' && dlg._next) { e.preventDefault(); dlg._next(); }
      if (e.key === 'ArrowLeft' && dlg._prev) { e.preventDefault(); dlg._prev(); }
    });
  }
  const it = items[i], id = String(it.id).padStart(4, '0');
  const video = el('video', { controls: '', autoplay: '', playsinline: '', preload: 'auto', poster: it.files.find(f => f.endsWith('.jpg')) || '' });
  for (const f of it.files.filter(f => /\.(webm|mp4)$/.test(f)).sort((a, b) => (a.endsWith('mp4') ? -1 : 1) - (b.endsWith('mp4') ? -1 : 1)))
    video.append(el('source', { src: f, type: f.endsWith('webm') ? 'video/webm' : 'video/mp4' }));
  // the game's subtitles as a caption track, and its cut point (the openings stop a little before the file ends)
  const mv = movies?.get(it.id);
  if (mv?.subtitles) video.append(el('track', { kind: 'subtitles', src: mv.subtitles, srclang: 'en', label: 'Game subtitles', default: '' }));
  if (mv?.cut) video.addEventListener('timeupdate', () => { if (video.currentTime >= mv.cut) { video.pause(); video.currentTime = mv.cut; } });
  const go = d => () => openPlayer(items, (i + d + items.length) % items.length);
  dlg._next = go(1); dlg._prev = go(-1);
  const close = el('button', { class: 'close', 'aria-label': 'Close' }, 'Close');
  close.onclick = () => dlg.close();
  const prev = el('button', {}, 'Previous'), next = el('button', {}, 'Next');
  prev.onclick = dlg._prev; next.onclick = dlg._next;
  dlg.querySelector('video')?.pause();
  dlg.replaceChildren(video, el('div', { class: 'bar' },
    el('strong', {}, mv ? `${mv.label} (#${id})` : `Video #${id}`), el('small', {}, [it.duration ? fmtTime(it.duration) : '', fmtSize(it.size), it.note || ''].filter(Boolean).join(', ')),
    el('span', { class: 'grow' }), el('small', {}, `${i + 1} / ${items.length}`), prev, next,
    ...it.files.map(f => el('a', { href: f, download: '' }, f.split('.').pop())), close));
  if (!dlg.open) dlg.showModal();
  video.focus();
}

// Audio entries: music streams (277-279), fighter voices (entries 324 + 6s and 325 + 6s of
// character slot s, named by the slot's model), stage sounds (the entry after a stage
// container), everything else is a sound bank.
function audioCategories() {
  const map = new Map();
  const items = state.manifest.items;
  const byId = new Map(items.map(it => [it.id, it]));
  const fighter = new Map();
  for (const it of items) for (const mo of it.models || []) if (mo.slot != null && mo.character_name) fighter.set(mo.slot, mo.character_name);
  for (const it of items) {
    if (it.kind !== 'adpcm') continue;
    const e = it.id;
    let c = { group: 'Sound banks', title: 'Sound bank', order: 4 };
    if (e >= 277 && e <= 279) c = { group: 'Music (stereo streams)', title: `Music stream ${e - 276}`, order: 0 };
    else if (e >= 324 && (e - 324) % 6 < 2 && fighter.has(Math.floor((e - 324) / 6))) {
      const name = fighter.get(Math.floor((e - 324) / 6));
      c = /slot|Placeholder/.test(name) ? { group: 'Other character voices', title: name, order: 3 } : { group: 'Fighter voices', title: `${name}, voice ${(e - 324) % 6 + 1}`, order: 1 };
    } else if (byId.get(e - 1)?.stages?.length) c = { group: 'Stage sounds', title: byId.get(e - 1).stages[0].name || `Stage #${e - 1}`, order: 2 };
    map.set(e, c);
  }
  return map;
}

function renderImages(grid) {
  const imgs = state.manifest.items.filter(matches).flatMap(it => (it.images || []).map(im => ({ ...im, id: it.id })));
  if (!imgs.length) { grid.append(el('div', { class: 'empty' }, 'No images found. Run the converter with the textures stage.')); return; }
  for (const im of imgs) {
    const name = im.file.split('/').pop();
    const img = el('img', { src: im.file, alt: name, loading: 'lazy', class: 'tex' });
    grid.append(el('div', { class: 'card' }, img, el('div', { class: 'meta' }, el('strong', {}, name),
      el('small', {}, `${im.width}x${im.height}, ${im.bpp}-bit, entry #${String(im.id).padStart(4, '0')} @0x${im.offset.toString(16)}`),
      el('small', {}, el('a', { href: im.file, download: '' }, 'png')))));
  }
}

function renderRaw() {
  const tb = $('#raw-table tbody'); tb.replaceChildren();
  for (const it of state.manifest.items.filter(matches)) {
    const tr = el('tr', {}, el('td', {}, String(it.id).padStart(4, '0')), el('td', {}, '0x' + it.sector.toString(16)),
      el('td', {}, fmtSize(it.size)), el('td', {}, it.sections ? `container/${it.sections.length}` : it.kind), el('td', {}, '0x' + it.key.toString(16).padStart(8, '0')),
      el('td', { class: 'head' }, it.head.slice(0, 32)));
    tr.onclick = () => { $$('tr.on').forEach(r => r.classList.remove('on')); tr.classList.add('on'); showHex(it); };
    tb.append(tr);
  }
}

async function showHex(it) {
  const pre = $('#hex');
  const rawFile = it.files.find(f => f.startsWith('raw/'));
  let bytes;
  if (rawFile) {
    const r = await fetch(rawFile, { headers: { Range: 'bytes=0-4095' } });
    bytes = new Uint8Array(await r.arrayBuffer()).slice(0, 4096);
  } else {
    bytes = Uint8Array.from(it.head.match(/../g) || [], h => parseInt(h, 16));
  }
  const lines = [`#${String(it.id).padStart(4, '0')}  ${it.kind}  ${it.size} bytes  sector 0x${it.sector.toString(16)}  aliases [${it.aliases.join(', ')}]`, it.error ? 'error: ' + it.error : ''];
  if (it.sections) {
    lines.push(`container: ${it.sections.length} sections`);
    it.sections.forEach((s, n) => lines.push(`  [${String(n).padStart(2)}] offset 0x${s.offset.toString(16).padStart(6, '0')}  size ${s.size}`));
  }
  lines.push('');
  for (let o = 0; o < bytes.length; o += 16) {
    const row = bytes.slice(o, o + 16);
    const hex = [...row].map(b => b.toString(16).padStart(2, '0')).join(' ').padEnd(47);
    const asc = [...row].map(b => b >= 32 && b < 127 ? String.fromCharCode(b) : '.').join('');
    lines.push(`${o.toString(16).padStart(6, '0')}  ${hex}  ${asc}`);
  }
  pre.textContent = lines.join('\n');
}

function bindToolbar() {
  const fightersChanged = async () => {
    if (!stageViewer?.root) return;
    const groups = characterGroups();
    const specs = await Promise.all(['p1', 'p2'].map(k => { const v = $(`[data-sopt=${k}]`).value; return v === '' ? null : fighterSpec(groups[+v].models[0]); }));
    $('#status').textContent = 'Loading fighters...';
    await stageViewer.setFighters(specs, stageViewer.fighterSpots);
    $('.round-btns').hidden = !specs.some(Boolean);
    $('#status').textContent = specs.filter(Boolean).map(f => f.name).join(' vs ') || '';
  };
  $('[data-sopt=sound]').onchange = e => { if (e.target.checked) stageSound(state.currentStage); else stageViewer?.stopSound(); };
  $('[data-sopt=shadows]').onchange = e => stageViewer?.setShadows(e.target.checked);
  $('[data-sopt=hud]').onchange = e => stageViewer?.setHud(e.target.checked);
  $('[data-sopt=winpose]').onchange = e => { if (stageViewer) stageViewer.winButton = +e.target.value; };
  $('[data-sopt=p1]').onchange = fightersChanged;
  $('[data-sopt=p2]').onchange = fightersChanged;
  $$('[data-round]').forEach(b => b.onclick = e => { e.target.blur(); stageViewer?.playRound(b.dataset.round); });
  $('[data-sopt=vfx]').onchange = e => stageViewer?.setVfx(e.target.checked);
  $('[data-sopt=objects]').onchange = e => stageViewer?.setObjects(e.target.checked);
  $('[data-sopt=flyby]').onclick = async e => {
    const b = e.target; b.blur();
    if (stageViewer?.flyby) { stageViewer.stopFlyby(); b.textContent = 'Fly-through'; return; }
    if (await stageViewer?.playFlyby(b.dataset.url)) b.textContent = 'Stop fly-through';
  };
  $('[data-sopt=cheer]').onclick = e => { e.target.blur(); stageViewer?.crowdCheer(); };
  $('[data-sopt=drawdist]').onchange = e => { if (stageViewer) stageViewer.gameDrawDistance = e.target.checked; };
  $('[data-sopt=fly]').onchange = e => {
    stageViewer?.setFly(e.target.checked);
    $('#fly-hint').hidden = !e.target.checked;
    store.set('fly', e.target.checked ? '1' : '');
  };
  const v = () => modelViewer;
  $('[data-opt=skeleton]').onchange = e => v()?.setSkeleton(e.target.checked);
  $('[data-opt=hands]').onchange = e => { const v = modelViewer; if (!v?.hands) return; const p = e.target.value; if (p === '') v.setHands(v.hands); else v.setHands(v.hands, +p, +p, true); };
  $('[data-opt=headtrack]').onchange = e => v()?.setHeadTracking(e.target.checked);
  $('[data-opt=wireframe]').onchange = e => v()?.setWireframe(e.target.checked);
  $('[data-opt=uv]').onchange = e => v()?.setUvChecker(e.target.checked);
  $('[data-opt=anim]').onchange = e => v()?.play(e.target.value);
  $('[data-opt=bank]').onchange = async e => {
    if (!v()?.root || !e.target.value) return;
    $('#status').textContent = `Loading motion bank ${e.target.value}...`;
    const names = await v().loadClips(`motions/${e.target.value}.glb`);
    $('[data-opt=anim]').replaceChildren(el('option', { value: '' }, 'No animation'), ...names.map(n => el('option', { value: n }, n)));
    $('#status').textContent = `${names.length} motions loaded (exact curves in motions/${e.target.value}.t4mot)`;
  };
  $('[data-opt=play]').onclick = e => { e.target.textContent = v()?.toggle() ? 'Pause' : 'Play'; };
  $('[data-opt=scrub]').oninput = e => v()?.scrub(+e.target.value);
  $('[data-opt=speed]').onchange = e => { if (v()) v().speed = +e.target.value; };
}

// Character select screen demo (select.js); built once, paused while another tab is shown
let selectDemo = null, selectLoading = false;
async function renderSelect() {
  if (selectDemo) { selectDemo.setActive(true); if (state.autostartSelect) { state.autostartSelect = false; selectDemo.restart(); } return; }
  if (selectLoading) return;
  selectLoading = true;
  if (!state.manifest.select) { $('#select-view').replaceChildren(el('div', { class: 'empty' }, 'No select screen data in the manifest. Run t4conv convert (stage "select", needs ffmpeg).')); return; }
  const { SelectScreen } = await import('./select.js');
  const host = $('#select-view');
  selectDemo = new SelectScreen(host, state.manifest);
  window.__sel = selectDemo; // used by the headless tests
  const start = el('button', { class: 'select-start' }, 'Click or press Enter to start (sound on)');
  start.onclick = () => selectDemo.start();
  host.append(start); selectDemo.overlay = start;
  const show = () => {
    $('#select-status').replaceChildren(...selectDemo.status().map(s => el('div', {}, el('strong', {}, `${s.player}P`), el('span', {}, s.fighter), el('small', {}, s.confirmed ? 'selected' : 'choosing'))));
  };
  let last = '';
  selectDemo.onFrame = () => { const k = JSON.stringify(selectDemo.status()); if (k !== last) { last = k; show(); } };
  $('[data-selopt=music]').onchange = e => selectDemo.setMusic(e.target.checked);
  $('[data-selopt=timer]').onchange = e => { selectDemo.timerOn = e.target.checked; };
  $('[data-selopt=volume]').oninput = e => selectDemo.setVolume(+e.target.value);
  $('[data-selopt=restart]').onclick = e => { e.target.blur(); selectDemo.restart(); };
  selectDemo.onDone = (choices, stage) => { if ($('[data-selopt=fight]')?.checked) startFight(choices, stage); };
  selectDemo.stageSelect = $('[data-selopt=stagesel]')?.checked ?? true;
  $('[data-selopt=stagesel]').onchange = e => { selectDemo.stageSelect = e.target.checked; selectDemo.panel = null; };
  selectDemo.setActive(state.tab === 'select');
  show();
  if (state.autostartSelect) { state.autostartSelect = false; selectDemo.start(); }
}

// Select screen -> VS screen -> fight (vs_screen.rs, vsscreen.js): VS BATTLE with a random stage of 0..9 (the cursor
// starts on RANDOM), both fighters at the stage's round-start spots, then the round-1 intro.
let vsScreen = null, stageArea = null;
async function startFight(choices, stage) {
  const doc = state.manifest.menu?.vs, fight = state.manifest.menu?.fight; if (!doc) return;
  const [vd, fd] = await Promise.all([fetch(doc).then(r => r.json()), fight ? fetch(fight).then(r => r.json()).catch(() => null) : null]);
  if (!vsScreen) { const { VsScreen } = await import('./vsscreen.js'); vsScreen = new VsScreen($('#select-view'), vd, fd?.glyphs); runVs(); }
  selectDemo.active = false;
  const se = fd?.voices?.se || {};
  vsScreen.start(choices.map(c => c.roster), vd.title.vs, ids => playPair(ids.map(id => se['0x' + id.toString(16)])));
  vsScreen.onDone = async () => {
    const v = stage ? stage.id : Math.floor(Math.random() * 10), item = state.manifest.items.find(i => i.id === 995 + (state.manifest.entry_shift || 0) + 4 * v);
    stageArea = stage ? stage.area : null;
    setTab('stages');
    const name = item?.stages?.[0]?.name;
    const row = name && [...$$('#stage-list .row')].find(r => r.firstChild?.textContent.startsWith(name + " "));
    for (const [k, c] of [['p1', choices[0]], ['p2', choices[1]]]) {
      const sel = $(`[data-sopt=${k}]`), first = c.name.split(' ')[0].toLowerCase();
      const o = [...sel.options].find(o => o.textContent.toLowerCase().startsWith(first)) || [...sel.options].find(o => o.textContent.toLowerCase().includes(first));
      if (o) sel.value = o.value;
    }
    if (row) await row.onclick();
    await stageViewer?.ready?.();
    const t0 = performance.now();
    while (stageViewer && (stageViewer.fightersOnStage?.length || 0) < 2 && performance.now() - t0 < 60000) await new Promise(r => setTimeout(r, 100));
    stageViewer?.playRound('intro');
  };
}
function runVs() { const loop = () => { requestAnimationFrame(loop); if (!vsScreen?.on) return; vsScreen.step(); vsScreen.draw(); }; requestAnimationFrame(loop);
  addEventListener('keydown', e => { if (vsScreen?.on && (e.code === 'Enter' || e.code === 'Escape' || e.code === 'KeyP')) { vsScreen.input('start'); e.preventDefault(); } }); }
// two SEs hard left and hard right (0x225068)
let pairCtx = null;
async function playPair(sounds) {
  try {
    pairCtx ||= new AudioContext(); if (pairCtx.state === 'suspended') await pairCtx.resume();
    sounds.forEach(async (s, i) => {
      if (!s) return;
      const buf = await pairCtx.decodeAudioData(await (await fetch(s.file)).arrayBuffer());
      const src = pairCtx.createBufferSource(), pan = pairCtx.createStereoPanner(), g = pairCtx.createGain();
      src.buffer = buf; pan.pan.value = i ? 1 : -1; g.gain.value = s.volume ?? 1;
      src.connect(g).connect(pan).connect(pairCtx.destination); src.start();
    });
  } catch { /* no audio */ }
}

// THEATER demo (theater.js)
let theaterDemo = null, theaterLoading = false;
async function renderTheater() {
  if (theaterDemo) { theaterDemo.setActive(true); return; }
  if (theaterLoading) return;
  if (!state.manifest.menu?.theater) { $('#theater-view').replaceChildren(el('div', { class: 'empty' }, 'No Theater data in the manifest. Run t4conv convert (stage "menu").')); return; }
  theaterLoading = true;
  const { TheaterScreen } = await import('./theater.js');
  const host = $('#theater-view');
  theaterDemo = new TheaterScreen(host, state.manifest);
  window.__theater = theaterDemo; // used by the headless tests
  const start = el('button', { class: 'select-start' }, 'Click or press Enter to start (sound on)');
  start.onclick = () => theaterDemo.start();
  host.append(start); theaterDemo.overlay = start;
  let last = '';
  theaterDemo.onFrame = () => { const k = theaterDemo.status(); if (k !== last) { last = k; $('#theater-status').textContent = k; } };
  theaterDemo.setActive(state.tab === 'theater');
  // story mode: one entry per story index, named after its first player slot
  const sel = $('[data-story=who]');
  if (sel && state.manifest.menu?.story && !sel.options.length) {
    const S = await (await fetch(state.manifest.menu.story)).json();
    const groups = characterGroups();
    S.stories.forEach((_, m) => {
      const slot = S.story_of_slot.findIndex(i => i === m);
      const g = groups.find(g => g.models.some(mm => moveSlotOf(mm) === slot));
      sel.append(el('option', { value: m }, (g?.models[0]?.character_name || g?.name || `Story ${m}`).replace(/^Force slot: (.+) copy$/, '$1')));
    });
    $('[data-story=start]').onclick = e => { e.target.blur(); runStory(+sel.value); };
    $('[data-story=stop]').onclick = e => { e.target.blur(); storyRun = null; theaterDemo.stopAll(); $('#theater-status').textContent = 'Story stopped'; };
  }
}

// STORY BATTLE (story.rs, research 0x2b8e60): per fight a byte script, 0x19 the next text page set (Theater page
// player), 0x04 the VS screen (STAGE n / FINAL STAGE) and the fight (stage viewer: intro, then 1P wins), 0x1d the next
// movie. Opponents and stages are drawn once at the start: fixed ones from the story record, the rest a random unused
// block (never the player's, a fixed one or an excluded one) and a random unused stage of the arcade ladder.
let storyRun = null;
const sleep = ms => new Promise(r => setTimeout(r, ms));
async function runStory(m) {
  if (storyRun) return;
  const menu = state.manifest.menu, get = u => fetch(u).then(r => r.json());
  const [S, vd, fd] = await Promise.all([get(menu.story), get(menu.vs), menu.fight ? get(menu.fight) : null]);
  const st = S.stories[m]; if (!st) return;
  const token = storyRun = {};
  const live = () => storyRun === token;
  const playerSlot = S.story_of_slot.findIndex(i => i === m);
  const blockOf = slot => S.blocks.findIndex(b => b.includes(slot));
  const pb = blockOf(playerSlot), fixed = new Map(st.opponents.map(o => [o[0], o])), fixedStage = new Map(st.stages.map(s => [s[0], s[1]]));
  const pool = [...Array(19).keys()].filter(b => b !== pb && b !== S.boss_block && !st.excluded.includes(b) && !st.opponents.some(o => o[1] === b));
  const usedStages = new Set(st.stages.map(s => s[1]));
  const pick = a => a.splice(Math.floor(Math.random() * a.length), 1)[0];
  const fights = st.scripts.map((_, k) => {
    let opp;
    if (fixed.has(k)) { const [, b, mask] = fixed.get(k); const slots = S.blocks[b]; const c = slots.findIndex((_, i) => mask >> i & 1); opp = slots[Math.max(0, c)]; }
    else if (k === st.scripts.length - 1) opp = S.blocks[S.boss_block][0];
    else opp = S.blocks[pick(pool)]?.[0];
    let stage = fixedStage.get(k);
    if (stage == null) { const cand = (vd.ladder[k] || []).filter(x => !usedStages.has(x)); stage = cand.length ? cand[Math.floor(Math.random() * cand.length)] : S.final_stage; usedStages.add(stage); }
    return { opp, stage };
  });
  let pi = 0, mi = 0;
  const status = t => { $('#theater-status').textContent = `Story: ${t}`; };
  try {
    for (let k = 0; k < st.scripts.length && live(); k++) {
      for (const b of st.scripts[k]) {
        if (!live()) break;
        if (b === 0x19) { status(`text page set ${st.pages[pi]}`); setTab('theater'); await theaterReady(); await theaterDemo.run([[0, st.pages[pi++]]]); }
        else if (b === 0x1d) { status(`movie ${48 + st.movies[mi]}`); setTab('theater'); await theaterReady(); await theaterDemo.run([[2, st.movies[mi++]]]); }
        else if (b === 0x04) {
          const f = fights[k], title = k === st.scripts.length - 1 ? vd.title.arcade_final : vd.title.arcade.replace('%d', k + 1);
          status(`${title}`);
          await storyFight(playerSlot, f.opp, f.stage, title, vd, fd, live);
        }
      }
    }
    status('cleared');
  } finally { if (live()) storyRun = null; }
}
async function theaterReady() {
  for (let i = 0; i < 100 && !theaterDemo; i++) await sleep(100);
  if (!theaterDemo.started) await theaterDemo.start();
}
// one story fight: VS screen, the stage with both fighters, the round-1 intro, then the player's K.O. win and win pose
async function storyFight(p1, p2, stage, title, vd, fd, live) {
  setTab('select'); await sleep(50);
  if (!vsScreen) { const { VsScreen } = await import('./vsscreen.js'); vsScreen = new VsScreen($('#select-view'), vd, fd?.glyphs); runVs(); }
  if (selectDemo) selectDemo.active = false;
  const roster = s => fd?.slot_roster?.[s] ?? 0, se = fd?.voices?.se || {};
  await new Promise(res => { vsScreen.onDone = res; vsScreen.start([roster(p1), roster(p2)], title, ids => playPair(ids.map(id => se['0x' + id.toString(16)]))); });
  if (!live()) return;
  setTab('stages');
  const groups = characterGroups();
  for (const [k, slot] of [['p1', p1], ['p2', p2]]) {
    const sel = $(`[data-sopt=${k}]`);
    const o = [...sel.options].find(o => o.value !== '' && groups[+o.value]?.models.some(mm => moveSlotOf(mm) === slot));
    if (o) sel.value = o.value;
  }
  const item = state.manifest.items.find(i => i.id === 995 + (state.manifest.entry_shift || 0) + 4 * stage), name = item?.stages?.[0]?.name;
  const row = name && [...$$('#stage-list .row')].find(r => r.firstChild?.textContent.startsWith(name + ' '));
  if (row) await row.onclick();
  const t0 = performance.now();
  while (live() && (stageViewer?.fightersOnStage?.length || 0) < 2 && performance.now() - t0 < 60000) await sleep(100);
  if (!live()) return;
  stageViewer.playRound('intro');
  await sleep(500);
  while (live() && stageViewer.roundSeq) await sleep(200);
  await sleep(1500);
  if (!live()) return;
  stageViewer.playRound('p1');
  await sleep(9000);
}

// Mode select demo (menu.js)
let menuDemo = null;
async function renderMenu() {
  if (menuDemo) { menuDemo.setActive(true); return; }
  if (!state.manifest.menu) { $('#menu-view').replaceChildren(el('div', { class: 'empty' }, 'No mode select data in the manifest. Run t4conv convert (stage "menu").')); return; }
  const { MenuScreen } = await import('./menu.js');
  const host = $('#menu-view');
  menuDemo = new MenuScreen(host, state.manifest);
  const start = el('button', { class: 'select-start' }, 'Click or press Enter to start (sound on)');
  start.onclick = () => menuDemo.start();
  host.append(start); menuDemo.overlay = start;
  const show = () => $('#menu-status').replaceChildren(el('div', {}, el('strong', {}, 'Cursor'), el('span', {}, menuDemo.status())));
  menuDemo.onChange = show;
  let last = '';
  menuDemo.onFrame = () => { const k = menuDemo.status(); if (k !== last) { last = k; show(); } };
  menuDemo.onConfirm = async (name, kind) => {
    if (kind === 12) { setTab('theater'); return; }
    if (kind === 11) { $('#status').textContent = `${name}: this screen is not rebuilt yet.`; return; }
    $('#status').textContent = `${name}: continuing to the character select screen.`;
    state.autostartSelect = true;
    setTab('select');
  };
  for (const k of ['theater', 'fresh', 'idle']) $(`[data-menuopt=${k}]`).onchange = e => menuDemo.setOption(k, e.target.checked);
  $('[data-menuopt=pads]').onchange = e => menuDemo.setOption('pads', e.target.checked ? 2 : 1);
  $('[data-menuopt=volume]').oninput = e => menuDemo.setVolume(+e.target.value);
  $('[data-menuopt=restart]').onclick = e => { e.target.blur(); menuDemo.restart(); };
  menuDemo.setActive(state.tab === 'menu');
  show();
}

async function main() {
  $$('.tabs button').forEach(b => b.onclick = () => setTab(b.dataset.tab));
  $$('.subtabs button').forEach(b => b.onclick = () => { state.media = b.dataset.media; store.set('media', state.media); renderMedia(); });
  $('#search').oninput = e => { state.filter = e.target.value; render(); };
  bindToolbar();
  state.media = store.get('media') || 'video';
  try {
    state.manifest = await (await fetch('manifest.json')).json();
  } catch {
    $('#status').textContent = 'manifest.json not found. Run t4conv convert first, then t4conv serve.';
    return;
  }
  const items = state.manifest.items, count = k => items.filter(i => i.kind === k).length;
  $('#status').textContent = `Phase ${state.manifest.phase}: ${items.length} entries, ${count('video')} videos, ${count('adpcm')} audio, ${items.reduce((n, i) => n + (i.images?.length || 0), 0)} textures, ${count('unknown')} unidentified. Index at ELF+${state.manifest.index_elf_offset}.`;
  setTab(store.get('tab') || 'media');
}
main();
