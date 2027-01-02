/* Furnishing-set planner: which sets give the most gifts per Realm Currency spent.
 *
 * Pure logic (no DOM, no Tauri) so it can be tested with node: see scripts/test_home_planner.js.
 *
 * data  = furnishing_data.json (made by scripts/gen_furnishing_data.py)
 * state = { characters:[avatarId], planned:[avatarId], claimed:[eventId], learned_sets:[setId], learned_furnishings:[id], owned:{id:count} }
 * opts  = { includeBlocked:boolean, includePlanned:boolean, budget:number|null }
 *
 * What has to be bought for a set:
 *   - the set's blueprint, unless learned;
 *   - for each furnishing with pieces missing: its blueprint (once, unless learned), or, for furnishings that
 *     are bought as items, one purchase per missing piece.
 * One set can be placed, its gifts claimed, and taken down before the next, so a purchase that several sets
 * with gifts left need is split between them: that is the price used for the value (`cost`).  `cash` is what
 * leaves the wallet if the set is done first.
 * value = gifts left / cost.  Equal values: more gifts first, then fewer pieces to make.
 */
(function (root) {
  'use strict';

  const EPS = 1e-9;

  function context(data, state, opts) {
    const o = opts || {};
    return {
      byId: new Map((data.furnishings || []).map(f => [f.id, f])),
      // Characters in the character planner may be counted as if they were already there.
      characters: new Set([...(state.characters || []), ...((o.includePlanned && state.planned) || [])]),
      claimed: new Set(state.claimed || []),
      sets: new Set(state.learned_sets || []),
      furnishings: new Set(state.learned_furnishings || []),
      owned: { ...(state.owned || {}) },
      includeBlocked: !!o.includeBlocked,
    };
  }

  // What one set needs, without regard to the other sets.
  function needs(set, ctx) {
    const units = [];     // purchases: { key, price }
    const blockers = [];  // what Realm Currency can't buy: { name, how }
    const parts = [];
    const notes = [];
    let pieces = 0;

    const setLearned = ctx.sets.has(set.id);
    if (!setLearned) {
      if (set.shop) units.push({ key: 'set:' + set.id, price: set.shop.price });
      else blockers.push({ name: set.name, isSet: true, how: [] });
    }

    for (const c of set.components || []) {
      const f = ctx.byId.get(c.id) || { id: c.id };
      const name = f.name || String(c.id);
      const have = ctx.owned[c.id] || 0;
      const missing = Math.max(c.qty - have, 0);
      const part = { id: c.id, name, qty: c.qty, have, missing, via: 'have', price: 0, keys: [] };
      parts.push(part);
      if (!missing) continue;
      pieces += missing;
      if (f.craftable && ctx.furnishings.has(c.id)) {
        part.via = 'learned';
      } else if (f.craftable && f.blueprint) {
        part.via = 'blueprint';
        part.price = f.blueprint.price;
        part.keys.push('bp:' + c.id);
        units.push({ key: 'bp:' + c.id, price: f.blueprint.price });
      } else if (f.direct) {
        part.via = 'direct';
        part.price = f.direct.price * missing;
        // The k-th piece of an item is one purchase, whichever set it is for.
        for (let k = have + 1; k <= c.qty; k++) {
          const key = 'item:' + c.id + '#' + k;
          part.keys.push(key);
          units.push({ key, price: f.direct.price });
        }
        if (f.direct.limit && missing > f.direct.limit) {
          if (f.direct.daily) notes.push({ name, daily: f.direct.limit, missing });
          else blockers.push({ name, limit: f.direct.limit, missing, how: f.source || [] });
        }
      } else {
        part.via = 'blocked';
        blockers.push({ name, how: f.source || [] });
      }
    }
    return { set, setLearned, units, blockers, parts, notes, pieces };
  }

  // The sets with a gift left, priced with what they share.
  function evaluate(sets, ctx) {
    const open = [];
    for (const set of sets) {
      const owned = (set.characters || []).filter(c => ctx.characters.has(c.id));
      const left = owned.filter(c => !ctx.claimed.has(c.event));
      if (!left.length) continue;
      open.push({ ...needs(set, ctx), owners: owned, left });
    }
    const counted = r => ctx.includeBlocked || !r.blockers.length;
    const users = new Map();
    for (const r of open) {
      if (!counted(r)) continue;
      for (const u of r.units) {
        if (!users.has(u.key)) users.set(u.key, []);
        users.get(u.key).push(r);
      }
    }
    return open.map(r => {
      const sharedWith = new Set();
      let cash = 0;
      let cost = 0;
      for (const u of r.units) {
        const others = (users.get(u.key) || []).filter(x => x !== r);
        others.forEach(x => sharedWith.add(x.set.name));
        cash += u.price;
        cost += u.price / (others.length + 1);
      }
      const gifts = r.left.length;
      return {
        id: r.set.id, name: r.set.name, set: r.set, setLearned: r.setLearned,
        gifts, left: r.left, owners: r.owners,
        cash, cost, value: cost > 0 ? gifts / cost : Infinity,
        pieces: r.pieces, parts: r.parts, blockers: r.blockers, notes: r.notes,
        sharedWith: [...sharedWith].sort(),
      };
    });
  }

  function byValue(a, b) {
    // A set with nothing left to get can be placed right away, so it comes before all others.
    const complete = (b.pieces === 0) - (a.pieces === 0);
    if (complete) return complete;
    const free = (b.cost < EPS) - (a.cost < EPS);
    if (free) return free;
    if (a.cost >= EPS && Math.abs(a.value - b.value) > EPS) return b.value - a.value;
    return b.gifts - a.gifts || a.pieces - b.pieces || a.name.localeCompare(b.name);
  }

  // Every set with a gift left, best value first.
  function rank(data, state, opts) {
    const all = evaluate(data.sets || [], context(data, state, opts)).sort(byValue);
    return {
      ok: all.filter(r => !r.blockers.length),
      blocked: all.filter(r => r.blockers.length),
    };
  }

  // A buying order: the best value next, counting what is learned and owned after each.
  function plan(data, state, opts) {
    const o = opts || {};
    const budget = typeof o.budget === 'number' && o.budget >= 0 ? o.budget : null;
    const ctx = context(data, state, o);
    let pool = (data.sets || []).slice();
    const steps = [];
    let spent = 0;
    let gifts = 0;
    for (;;) {
      const best = evaluate(pool, ctx)
        .filter(r => (ctx.includeBlocked || !r.blockers.length) && (budget === null || spent + r.cash <= budget))
        .sort(byValue)[0];
      if (!best) break;
      spent += best.cash;
      gifts += best.gifts;
      steps.push({ ...best, spentAfter: spent });
      ctx.sets.add(best.id);
      for (const p of best.parts) {
        if (p.via === 'blocked') continue;
        if (p.via === 'blueprint') ctx.furnishings.add(p.id);
        ctx.owned[p.id] = Math.max(ctx.owned[p.id] || 0, p.qty);
      }
      pool = pool.filter(s => s.id !== best.id);
    }
    return { steps, spent, gifts, budget };
  }

  const api = { rank, plan };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  else root.HomePlanner = api;
})(typeof window !== 'undefined' ? window : globalThis);
