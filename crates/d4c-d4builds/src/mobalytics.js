// Runs inside a rendered Mobalytics build page and returns the build the page
// embeds in `window.__PRELOADED_STATE__` as a JSON string, trimmed to what the
// importer uses. Returns "null" while the page (or its data) is not ready.
(() => {
  const state = window.__PRELOADED_STATE__;
  const queries = state && state.diablo4State && state.diablo4State.apollo
    && state.diablo4State.apollo.graphqlV2 && state.diablo4State.apollo.graphqlV2.queries;
  if (!queries) return "null";

  // The build document, wherever the page's queries keep it.
  let doc = null;
  const find = (o, depth) => {
    if (doc || !o || typeof o !== "object" || depth > 8) return;
    if (o.data && o.data.buildVariants && Array.isArray(o.content)) {
      doc = o;
      return;
    }
    for (const v of Object.values(o)) find(v, depth + 1);
  };
  for (const q of queries) find(q.state && q.state.data, 0);
  if (!doc) return "null";

  const slugs = (list) => (list || []).filter(Boolean).map((s) => ({
    id: s.id || s.slug || "",
    greater: !!s.isGreater,
  }));

  const titles = {};
  for (const c of doc.content || []) {
    for (const v of (c.data && c.data.childrenVariants) || []) titles[v.id] = v.title;
  }
  const tag = ((doc.tags && doc.tags.data) || []).find((t) => t.groupSlug === "class");

  const variants = doc.data.buildVariants.values.map((v) => {
    const slots = ((v.genericBuilder && v.genericBuilder.slots) || []).map((s) => {
      const e = s.gameEntity || {};
      const m = e.modifiers || {};
      return {
        slot: s.gameSlotSlug || "",
        slug: e.slug || "",
        title: e.title || "",
        kind: e.type || "",
        rarity: (e.entity && e.entity.rarity) || null,
        mythic: !!m.isMythic,
        stats: slugs(m.gearStats),
        implicit: slugs(m.implicitStats),
        tempered: slugs(m.temperingStats),
        seal: slugs(m.sealStats),
        charm: slugs(m.charmStats),
        sockets: (m.socketStats || []).filter(Boolean).map((x) => ({ slug: x.slug || "", kind: x.type || "" })),
      };
    });
    const tree = ((v.skillTree && v.skillTree.skills) || []).map((s) => ({
      slug: (s.skill && s.skill.slug) || "",
      kind: (s.skill && s.skill.type && s.skill.type.id) || "",
      action: s.actionType || "",
    }));
    const bar = ((v.assignedSkills && v.assignedSkills.skills) || [])
      .filter((s) => s && s.skill)
      .sort((a, b) => (a.position || 0) - (b.position || 0))
      .map((s) => ({ slug: s.skill.slug || "", name: s.skill.name || "" }));
    const p = v.paragon || {};
    const paragon = {
      boards: (p.boards || []).map((b) => ({
        board: (b.board && b.board.slug) || "",
        glyph: (b.glyph && b.glyph.slug) || null,
        glyph_level: b.glyphLevel || 0,
        rotation: b.rotation || 0,
        x: b.x || 0,
        y: b.y || 0,
      })),
      nodes: (p.nodes || []).map((n) => n.slug || ""),
    };
    const merc = v.mercenary || {};
    const slugOf = (o) => (o && o.slug) || null;
    // One entry per point: a node with 3 points comes up 3 times.
    const warPlans = ((v.warPlan && v.warPlan.warplanTrees) || []).map((t) => ({
      tree: (t.warplanTree && t.warplanTree.slug) || "",
      nodes: (t.warplanNodes || []).map((n) => (n && n.slug) || "").filter(Boolean),
    }));
    return {
      id: String(v.id),
      title: titles[v.id] || null,
      slots,
      tree,
      bar,
      paragon,
      war_plans: warPlans,
      mercenary: {
        main: slugOf(merc.primaryMercenary),
        reinforcement: slugOf(merc.reinforcementMercenary),
        skill: slugOf(merc.skill),
        tree: (merc.skillTree || [])
          .filter((s) => s && s.actionType !== "DEACTIVATE")
          .map((s) => slugOf(s.skill))
          .filter(Boolean),
      },
    };
  });

  return JSON.stringify({
    id: doc.id || "",
    slug: doc.slugifiedName || "",
    name: doc.data.name || "",
    class: tag ? tag.name : null,
    preview: doc.data.previewVariantId ? String(doc.data.previewVariantId) : null,
    variants,
  });
})()
