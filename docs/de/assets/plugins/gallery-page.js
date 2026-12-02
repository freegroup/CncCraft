// The gallery page: every plugin of the gallery as a card with a live picture, grouped by topic.
// A click opens it in the playground. The data comes from gallery.js (window.PLUGIN_GALLERY),
// written by the docs build from the plugins in crates/cnc-plugins/gallery.

(function () {
  "use strict";

  const runtime = window.PluginRuntime;
  const data = window.PLUGIN_GALLERY;
  const english = runtime.language() === "en";

  // The board the formulas in the defaults see, as in a new job.
  const BOARD = { platte_b: 300, platte_l: 200, platte_d: 18 };

  function element(tag, className, content) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (content !== undefined) node.textContent = content;
    return node;
  }

  function build(root) {
    const playground = root.dataset.playground;
    const cards = [];

    // a chosen few (data-keys), in one row without headings
    if (root.dataset.keys) {
      const grid = element("div", "galerie-raster");
      root.appendChild(grid);
      for (const key of root.dataset.keys.split(",")) {
        const plugin = data.plugins.find((p) => p.key === key);
        if (plugin) cards.push(card(plugin, grid, playground));
      }
      drawAll(cards);
      return;
    }

    for (const category of data.categories) {
      const plugins = data.plugins.filter((plugin) => plugin.category === category.id);
      if (plugins.length === 0) continue;

      root.appendChild(element("h2", "", english ? category.title_en : category.title));
      const grid = element("div", "galerie-raster");
      root.appendChild(grid);

      for (const plugin of plugins) {
        cards.push(card(plugin, grid, playground));
      }
    }

    // Draw the pictures one after another, so the page stays quick to scroll.
    drawAll(cards);
  }

  // One card: the picture (drawn later), the name, the help, the way to the playground.
  function card(plugin, grid, playground) {
    const box = element("a", "galerie-karte");
    box.href = playground + "?p=" + encodeURIComponent(plugin.key);
    const picture = element("div", "galerie-bild");
    picture.appendChild(element("span", "galerie-warten", "…"));
    box.appendChild(picture);
    box.appendChild(element("h3", "", english ? plugin.title_en : plugin.title));
    box.appendChild(element("p", "", english ? plugin.help_en : plugin.help));
    box.appendChild(element("span", "galerie-oeffnen", english ? "Open in the playground →" : "Im Playground öffnen →"));
    grid.appendChild(box);
    return { plugin: plugin, picture: picture };
  }

  async function drawAll(cards) {
    for (const card of cards) {
      try {
        const declared = await runtime.declare(card.plugin.source);
        const values = runtime.workedOut(declared.params, {}, BOARD);
        const outlines = await runtime.draw(card.plugin.source, values);
        card.picture.replaceChildren(runtime.svg(outlines, { grid: false, names: false }));
      } catch (error) {
        card.picture.replaceChildren(element("span", "galerie-fehler", error.message || String(error)));
      }
    }
  }

  const root = document.getElementById("plugin-galerie");
  if (root && data) build(root);
})();
