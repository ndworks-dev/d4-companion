// Runs inside the rendered d4builds page and returns what the current tab
// shows as a JSON string. `TAB` is replaced before evaluation.
(() => {
  const q = (e, s) => e.querySelector(s);
  const qa = (e, s) => [...e.querySelectorAll(s)];
  const text = (e) => (e ? e.textContent.trim() : null);
  const file = (src) => (src || "").split("/").pop().replace(/\.[a-z]+$/, "");
  const tab = "TAB";

  if (tab === "gear") {
    const icon = q(document, ".builder__header__icon");
    return JSON.stringify({
      name: text(q(document, ".builder__header__name")),
      subtitle: text(q(document, ".builder__header__description")),
      class: icon ? [...icon.classList].find((c) => c !== "builder__header__icon") : null,
      items: qa(document, ".builder__gear__item").map((it) => {
        const name = q(it, ".builder__gear__name");
        return {
          name: text(name),
          rarity: name ? name.className : "",
          slot: text(q(it, ".builder__gear__slot")),
          sockets: qa(it, ".builder__gem__icon img").map((i) => i.alt),
        };
      }),
      stats: qa(document, ".builder__stats__group").map((g) => ({
        slot: [...g.classList].find((c) => c !== "builder__stats__group") || "",
        affixes: qa(g, ".builder__stat").map((s) => {
          const marker = q(s, ".dropdown__button__tempering");
          return {
            name: text(q(s, ".dropdown__button__wrapper span")),
            greater: !!q(s, ".greater__affix__button--filled"),
            marker: marker ? marker.alt : "",
          };
        }),
      })),
      skill_sections: qa(document, ".builder__skills__section").map((s) => ({
        title: text(q(s, ".builder__skills__title")),
        skills: qa(s, ".build__skill__icon").map((i) => i.alt),
      })),
    });
  }

  if (tab === "skills") {
    return JSON.stringify(
      qa(document, ".viewer-node.allocated").map((n) => {
        const icon = q(n, ".node-icon");
        const rank = text(q(n, ".node-rank-badge")) || "1";
        return {
          kind: n.classList.contains("large") ? "skill" : n.classList.contains("diamond") ? "upgrade" : "passive",
          name: icon ? icon.alt : "",
          icon: icon ? file(icon.src) : "",
          rank: parseInt(rank, 10) || 1,
        };
      })
    );
  }

  if (tab === "paragon") {
    // Summary list: a board's legendary name starts a group, glyphs follow it
    // (the first glyph, before any board name, belongs to the start board).
    const summary = qa(document, ".aspect__name").map((e) => ({
      board: e.classList.contains("aspect__name--board"),
      glyph: e.classList.contains("glyph"),
      name: text(e),
    }));
    const boards = qa(document, ".paragon__board").map((b) => {
      const m = /rotate\((-?\d+)deg\)/.exec(b.getAttribute("style") || "");
      return {
        rotation: m ? parseInt(m[1], 10) : 0,
        tiles: qa(b, ".paragon__board__tile.active").map((t) => {
          const r = [...t.classList].find((c) => /^r\d+$/.test(c));
          const c = [...t.classList].find((c) => /^c\d+$/.test(c));
          return [parseInt(r.slice(1), 10), parseInt(c.slice(1), 10)];
        }),
      };
    });
    return JSON.stringify({ summary, boards });
  }

  if (tab === "mercenaries") {
    const slots = qa(document, ".skill__tree__merc__button__wrapper").map((w) => {
      const img = q(w, "img");
      return {
        label: text(q(w, ".skill__tree__merc__label")),
        name: img ? img.alt : "",
        icon: img ? file(img.src) : "",
      };
    });
    const active = qa(document, ".skill__tree__item--active img").map((i) => i.alt);
    return JSON.stringify({ slots, active: [...new Set(active)] });
  }

  if (tab === "warplans") {
    // The War Plan tree shown. `layout` (every node's name) tells trees apart,
    // to know when a newly picked tree has replaced the previous one.
    const active = q(document, ".warplan-tab.active img");
    return JSON.stringify({
      tree: active ? active.alt : "",
      layout: qa(document, ".viewer-node .node-icon").map((i) => i.alt).join("|"),
      nodes: qa(document, ".viewer-node.allocated").map((n) => {
        const icon = q(n, ".node-icon");
        return {
          name: icon ? icon.alt : "",
          rank: parseInt(text(q(n, ".node-rank-badge")) || "1", 10) || 1,
        };
      }),
      path: qa(document, ".skill__tree__leveling__list .build__skill__icon").map((i) => i.alt),
    });
  }

  if (tab === "variants") {
    const input = q(document, ".builder__variant__input");
    return JSON.stringify({
      current: input ? input.value : null,
      names: qa(document, ".build-variant-dropdown .dropdown__option").map((o) => text(o)),
    });
  }
  return "null";
})()
