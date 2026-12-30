// The check page of the WASM Binding (ADR-0061): no framework, no styling. Everything the page
// holds is text: the documents the binding returns, and the text it throws.
import init, { LocalGame } from './pkg/tcg_wasm.js';

const RULESETS = '../../../rulesets/leader-ruleset/';
const FILES = {
  ruleset: RULESETS + 'leader-ruleset.yaml',
  catalog: RULESETS + 'leader-catalog.yaml',
  decks: [RULESETS + 'decks/deck-a.yaml', RULESETS + 'decks/deck-b.yaml'],
};

const element = (id) => document.getElementById(id);
const pretty = (value) => JSON.stringify(value, null, 2);

let game = null;
let version = null;
let humanSeat = null;

async function text(url) {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(url + ': ' + response.status);
  }
  return response.text();
}

function show(error) {
  element('error').textContent = error === null ? '' : String(error);
}

// Drains the steps the session has, shows the last Observed GameState, the Observed Events of every
// step since the last decision and the Observed Legal Actions as buttons, and the record at the end.
function advance() {
  const events = [];
  let last = null;
  for (;;) {
    const step = game.nextStep();
    if (step === undefined) {
      break;
    }
    last = JSON.parse(step);
    version = last.format_version;
    events.push(...last.events);
  }
  element('state').textContent = pretty(last.state);
  element('events').textContent = pretty(events);
  const actions = element('actions');
  actions.replaceChildren();
  for (const action of last.legal_actions) {
    const button = document.createElement('button');
    button.textContent = JSON.stringify(action);
    button.addEventListener('click', () => choose(action));
    actions.append(button);
  }
  element('concede').disabled = last.state.outcome !== null;
  if (last.state.outcome !== null) {
    element('record').textContent = game.record();
  }
}

function choose(action) {
  try {
    show(null);
    game.act(JSON.stringify({ format_version: version, action }));
    advance();
  } catch (thrown) {
    show(thrown);
  }
}

async function start() {
  try {
    show(null);
    element('record').textContent = '';
    element('concede').disabled = true;
    await init();
    const [ruleset, catalog, ...decks] = await Promise.all([
      text(FILES.ruleset),
      text(FILES.catalog),
      ...FILES.decks.map(text),
    ]);
    game = new LocalGame(ruleset, catalog, decks, element('seed').value, element('seat').value);
    humanSeat = Number(element('seat').value);
    advance();
  } catch (thrown) {
    show(thrown);
  }
}

element('start').addEventListener('click', start);
// Conceding is never among the Legal Actions (ADR-0093), so it has a button of its own.
element('concede').addEventListener('click', () => choose({ kind: 'concede', player: humanSeat }));
