/* Furnishing-set planner: which set gives the most gifts per Realm Currency spent.
 *
 * Pure logic (no DOM, no Tauri) so it can be unit-tested with node: see scripts/test_home_planner.js.
 *
 * data   = furnishing_data.json (made by scripts/gen_furnishing_data.py)
 * state  = { learnedSets:Set<setKey>, learnedBlueprints:Set<furnishingKey>, owned:{itemId:count}, claimed:Set<"setKey|Character"> }
 * chars  = Set of English names of the characters the player has
 * opts   = { priceMode:'discounted'|'list', includeBlocked:boolean, budget:number|null }
 *
 * Cost model: Realm Currency is the scarce thing (materials are not time-limited), so the cost of a set is
 *   - the price of the set's own blueprint, unless the set is already learned, plus
 *   - the price of the blueprint of every component that is not known yet (once per component, not per piece), plus
 *   - for components that are bought as finished items (no blueprint), price x pieces still missing.
 * Components whose blueprint can't be bought with Realm Currency (Adeptal Mirror, Trust Rank, quests, events,
 * Battle Pass, vendors, chests) are "blockers": they are listed with how to get them and are not given a price.
 */
(function (root) {
  'use strict';

  function normName(s) {
    return String(s || '')
      .toLowerCase()
      .replace(/[\u2018\u2019\u201B`]/g, "'")
      .replace(/[\u201C\u201D]/g, '"')
      .replace(/[^a-z0-9]+/g, ' ')
      .trim();
  }

  function pick(price, mode) {
    if (!price) return null;
    const v = mode === 'list' ? price.list : (price.discounted ?? price.list);
    return typeof v === 'number' ? v : null;
  }

  // How a furnishing (or a set blueprint) is obtained: one of buy / direct / special / chest / unknown.
  function resolveObtain(entry, mode) {
    if (!entry) return { kind: 'unknown', cost: null, how: [] };
    const o = entry.obtain || {};
    const depot = pick(o.depot, mode);
    if (depot !== null) return { kind: 'buy', cost: depot, how: ['Realm Depot'] };
    const direct = pick(o.direct, mode);
    if (direct !== null) return { kind: 'direct', cost: direct, stock: o.direct.stock ?? null, how: ['Realm Depot (item)'] };
    if (o.special && o.special.length) return { kind: 'special', cost: null, how: o.special.map(s => s.detail ? `${s.kind}: ${s.detail}` : s.kind) };
    if (o.chest) return { kind: 'chest', cost: null, how: ['Remarkable Chest (random)'] };
    return { kind: 'unknown', cost: null, how: [] };
  }

  function index(data) {
    const byKey = new Map();
    for (const f of data.furnishings || []) byKey.set(f.key, f);
    return byKey;
  }

  function evaluateSet(set, ctx) {
    const { byKey, learnedSets, learnedBp, owned, claimed, chars, mode } = ctx;
    const setKey = normName(set.name);
    const giftNames = (set.characters || []).filter(c => chars.has(c));
    const open = giftNames.filter(c => !claimed.has(setKey + '|' + c));
    const parts = [];
    const blockers = [];
    let cost = 0;
    let piecesMissing = 0;

    const setLearned = learnedSets.has(setKey);
    const bpEntry = byKey.get(setKey);
    const bpObtain = resolveObtain(bpEntry, mode);
    if (!setLearned) {
      if (bpObtain.kind === 'buy') cost += bpObtain.cost;
      else blockers.push({ what: set.name + ' (set blueprint)', kind: bpObtain.kind, how: bpObtain.how });
    }
    parts.push({ name: set.name + ' (set blueprint)', key: setKey, qty: 1, owned: 0, known: setLearned, isSet: true, obtain: bpObtain, cost: setLearned ? 0 : bpObtain.cost });

    for (const c of set.components || []) {
      const key = normName(c.name);
      const entry = byKey.get(key);
      const obtain = resolveObtain(entry, mode);
      const have = entry && entry.item_id != null ? (owned[entry.item_id] || 0) : 0;
      const missing = Math.max(c.qty - have, 0);
      piecesMissing += missing;
      const known = learnedBp.has(key);
      let partCost = 0;
      if (obtain.kind === 'direct') {
        // A finished item bought piece by piece (no blueprint). "known" means all pieces are already had.
        if (!known) {
          partCost = obtain.cost * missing;
          if (obtain.stock != null && missing > obtain.stock) {
            blockers.push({ what: c.name, kind: 'limit', how: [`Realm Depot sells at most ${obtain.stock}, ${missing} needed`] });
          }
        }
      } else if (!known) {
        if (obtain.kind === 'buy') partCost = obtain.cost;
        else blockers.push({ what: c.name, kind: obtain.kind, how: obtain.how });
      }
      cost += partCost;
      parts.push({ name: c.name, key, qty: c.qty, owned: have, missing, known, obtain, cost: partCost });
    }

    const free = cost === 0 && blockers.length === 0;
    return {
      name: set.name, key: setKey, place: set.place || null,
      gifts: open.length, giftNames: open, allGifts: giftNames, giftsTotal: giftNames.length,
      cost, blockers, parts, piecesMissing, free,
      ratio: open.length === 0 ? 0 : (cost === 0 ? Infinity : open.length / cost),
      setLearned,
    };
  }

  function makeCtx(data, state, chars, opts) {
    return {
      byKey: index(data),
      learnedSets: new Set(state.learnedSets || []),
      learnedBp: new Set(state.learnedBlueprints || []),
      owned: state.owned || {},
      claimed: new Set(state.claimed || []),
      chars: chars instanceof Set ? chars : new Set(chars || []),
      mode: (opts && opts.priceMode) || 'discounted',
    };
  }

  function byValue(a, b) {
    if (a.ratio !== b.ratio) return b.ratio - a.ratio || 0;
    if (a.gifts !== b.gifts) return b.gifts - a.gifts;
    if (a.cost !== b.cost) return a.cost - b.cost;
    return a.name.localeCompare(b.name);
  }

  // Every set on its own, best value first. Sets without a gift to get are left out.
  function rank(data, state, chars, opts) {
    const ctx = makeCtx(data, state, chars, opts);
    const all = (data.sets || []).map(s => evaluateSet(s, ctx)).filter(r => r.gifts > 0);
    const ok = all.filter(r => r.blockers.length === 0).sort(byValue);
    const blocked = all.filter(r => r.blockers.length > 0).sort(byValue);
    return { ok, blocked };
  }

  // A buying order: always take the best value next, and count what is learned on the way (blueprints
  // shared between sets are paid once). Stops when nothing is affordable.
  function plan(data, state, chars, opts) {
    const o = opts || {};
    const budget = typeof o.budget === 'number' && o.budget > 0 ? o.budget : null;
    const learnedSets = new Set(state.learnedSets || []);
    const learnedBp = new Set(state.learnedBlueprints || []);
    const claimed = new Set(state.claimed || []);
    const pool = (data.sets || []).slice();
    const steps = [];
    let spent = 0;
    let gifts = 0;
    for (;;) {
      const ctx = makeCtx(data, { learnedSets, learnedBlueprints: learnedBp, owned: state.owned, claimed }, chars, o);
      let cands = pool.map(s => evaluateSet(s, ctx)).filter(r => r.gifts > 0 && (o.includeBlocked || r.blockers.length === 0));
      if (budget !== null) cands = cands.filter(r => spent + r.cost <= budget);
      if (!cands.length) break;
      cands.sort(byValue);
      const best = cands[0];
      steps.push({ ...best, spentBefore: spent, spentAfter: spent + best.cost });
      spent += best.cost;
      gifts += best.gifts;
      learnedSets.add(best.key);
      for (const p of best.parts) if (!p.isSet) learnedBp.add(p.key);
      for (const g of best.giftNames) claimed.add(best.key + '|' + g);
      pool.splice(pool.findIndex(s => normName(s.name) === best.key), 1);
    }
    return { steps, spent, gifts, budget };
  }

  const api = { normName, resolveObtain, evaluateSet, rank, plan };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.HomePlanner = api;
})(typeof window !== 'undefined' ? window : globalThis);
