// The playground: a plugin's code on the left, its fields and a live picture on the right.
// Every change runs the plugin again (a moment after the last key press). Changes are kept in the
// browser per plugin until "Reset". The plugin can be downloaded as a file for CncCraft.

(function () {
  "use strict";

  const runtime = window.PluginRuntime;
  const data = window.PLUGIN_GALLERY;
  const english = runtime.language() === "en";
  const say = (de, en) => (english ? en : de);

  const STORE = "cnccraft-playground-";
  const BLANK = "vorlage";

  const state = {
    key: null,            // which plugin is open
    original: "",         // its code as the gallery has it
    params: [],           // the fields it declares
    values: {},           // what the fields hold (numbers, formulas, texts, true/false)
    board: { platte_b: 300, platte_l: 200, platte_d: 18 },
    run: 0,               // counts the runs, so a late answer of an older one is dropped
    timer: null,
  };

  // ---------------------------------------------------------------------------------------------
  // Building the page

  function element(tag, className, content) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (content !== undefined) node.textContent = content;
    return node;
  }

  const ui = {};

  function build(root) {
    // the bar on top: which plugin, and what can be done with it
    const bar = element("div", "pg-leiste");
    ui.choose = element("select", "pg-wahl");
    ui.choose.setAttribute("aria-label", say("Plugin", "Plugin"));
    for (const category of data.categories) {
      const group = element("optgroup");
      group.label = english ? category.title_en : category.title;
      for (const plugin of data.plugins.filter((p) => p.category === category.id)) {
        const option = element("option", "", english ? plugin.title_en : plugin.title);
        option.value = plugin.key;
        group.appendChild(option);
      }
      ui.choose.appendChild(group);
    }
    const blank = element("option", "", say("Leere Vorlage", "Blank template"));
    blank.value = BLANK;
    ui.choose.appendChild(blank);
    bar.appendChild(ui.choose);

    ui.reset = element("button", "pg-knopf", say("Zurücksetzen", "Reset"));
    ui.reset.title = say("Die eigenen Änderungen verwerfen", "Throw your changes away");
    ui.copy = element("button", "pg-knopf", say("Kopieren", "Copy"));
    ui.copy.title = say("Den Code in die Zwischenablage kopieren", "Copy the code to the clipboard");
    ui.download = element("button", "pg-knopf pg-haupt", say("Herunterladen", "Download"));
    ui.download.title = say("Als .js-Datei speichern, für den Plugin-Ordner von CncCraft", "Save as a .js file for CncCraft's plugin folder");
    for (const button of [ui.reset, ui.copy, ui.download]) {
      button.type = "button";
      bar.appendChild(button);
    }
    root.appendChild(bar);

    // the code on the left
    const main = element("div", "pg-haupt-bereich");
    const editor = element("div", "pg-editor");
    ui.gutter = element("div", "pg-zeilen");
    const code = element("div", "pg-code");
    ui.highlight = element("pre", "pg-farbe");
    ui.highlight.setAttribute("aria-hidden", "true");
    ui.text = element("textarea", "pg-text");
    ui.text.spellcheck = false;
    ui.text.setAttribute("aria-label", say("Code des Plugins", "The plugin's code"));
    ui.text.setAttribute("autocapitalize", "off");
    ui.text.setAttribute("autocomplete", "off");
    code.appendChild(ui.highlight);
    code.appendChild(ui.text);
    editor.appendChild(ui.gutter);
    editor.appendChild(code);
    main.appendChild(editor);

    // the picture, the fields and the board on the right
    const side = element("div", "pg-seite");
    ui.picture = element("div", "pg-bild");
    ui.info = element("div", "pg-info");
    ui.error = element("div", "pg-fehler");
    ui.error.hidden = true;
    ui.fields = element("div", "pg-felder");
    side.appendChild(ui.picture);
    side.appendChild(ui.info);
    side.appendChild(ui.error);
    side.appendChild(element("h3", "", say("Felder", "Fields")));
    side.appendChild(ui.fields);
    side.appendChild(element("h3", "", say("Platte", "Board")));
    side.appendChild(boardFields());
    side.appendChild(element("p", "pg-hinweis", say(
      "Zahlenfelder nehmen auch Formeln wie platte_d oder platte_b / 2 – das Plugin bekommt nur die Zahl.",
      "Number fields also take formulas like platte_d or platte_b / 2 – the plugin only gets the number.")));
    main.appendChild(side);
    root.appendChild(main);

    wire();
  }

  // The board's size and thickness, which formulas like platte_d read.
  function boardFields() {
    const box = element("div", "pg-felder");
    const names = [["platte_b", say("Breite", "Width")], ["platte_l", say("Länge", "Length")], ["platte_d", say("Dicke", "Thickness")]];
    for (const [name, label] of names) {
      const row = element("label", "pg-feld");
      row.appendChild(element("span", "", label + " (" + name + ")"));
      const input = element("input");
      input.type = "number";
      input.value = state.board[name];
      input.addEventListener("input", () => {
        const value = Number(input.value);
        if (Number.isFinite(value)) {
          state.board[name] = value;
          drawSoon();
        }
      });
      row.appendChild(input);
      box.appendChild(row);
    }
    return box;
  }

  function wire() {
    ui.choose.addEventListener("change", () => open(ui.choose.value));
    ui.text.addEventListener("input", () => {
      paint();
      save();
      runSoon();
    });
    ui.text.addEventListener("scroll", follow);
    ui.text.addEventListener("keydown", (event) => {
      // Tab writes two spaces instead of leaving the editor
      if (event.key === "Tab" && !event.shiftKey) {
        event.preventDefault();
        const start = ui.text.selectionStart;
        ui.text.setRangeText("  ", start, ui.text.selectionEnd, "end");
        ui.text.dispatchEvent(new Event("input"));
      }
    });
    ui.reset.addEventListener("click", () => {
      localStorage.removeItem(STORE + state.key);
      ui.text.value = state.original;
      ui.text.dispatchEvent(new Event("input"));
    });
    ui.copy.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(ui.text.value);
        flash(ui.copy, say("Kopiert ✓", "Copied ✓"));
      } catch (error) {
        ui.text.select();
      }
    });
    ui.download.addEventListener("click", () => {
      const file = new Blob([ui.text.value], { type: "text/javascript" });
      const link = document.createElement("a");
      link.href = URL.createObjectURL(file);
      link.download = (state.key === BLANK ? "mein-plugin" : state.key) + ".js";
      link.click();
      setTimeout(() => URL.revokeObjectURL(link.href), 1000);
    });
  }

  function flash(button, label) {
    const before = button.textContent;
    button.textContent = label;
    setTimeout(() => (button.textContent = before), 1500);
  }

  // ---------------------------------------------------------------------------------------------
  // Opening a plugin

  function open(key) {
    const plugin = data.plugins.find((p) => p.key === key);
    state.key = plugin ? key : BLANK;
    state.original = plugin ? plugin.source : data.template;
    state.values = {};
    state.params = [];
    ui.choose.value = state.key;
    history.replaceState(null, "", "?p=" + encodeURIComponent(state.key));

    let kept = null;
    try {
      kept = localStorage.getItem(STORE + state.key);
    } catch (error) {
      kept = null;
    }
    ui.text.value = kept || state.original;
    paint();
    runNow();
  }

  function save() {
    try {
      if (ui.text.value === state.original) {
        localStorage.removeItem(STORE + state.key);
      } else {
        localStorage.setItem(STORE + state.key, ui.text.value);
      }
    } catch (error) {
      // a browser that keeps nothing: the changes live as long as the page
    }
  }

  // ---------------------------------------------------------------------------------------------
  // Running: declare the fields, work the values out, draw.

  function runSoon() {
    clearTimeout(state.timer);
    state.timer = setTimeout(runNow, 300);
  }

  function drawSoon() {
    clearTimeout(state.timer);
    state.timer = setTimeout(drawNow, 150);
  }

  async function runNow() {
    const run = ++state.run;
    const source = ui.text.value;
    try {
      const declared = await runtime.declare(source);
      if (run !== state.run) return;
      showFields(declared.params);
      await drawNow();
    } catch (error) {
      if (run === state.run) fail(error);
    }
  }

  async function drawNow() {
    const run = ++state.run;
    try {
      const values = runtime.workedOut(state.params, state.values, state.board);
      const outlines = await runtime.draw(ui.text.value, values);
      if (run !== state.run) return;
      show(outlines);
    } catch (error) {
      if (run === state.run) fail(error);
    }
  }

  function show(outlines) {
    const picture = runtime.svg(outlines);
    ui.picture.replaceChildren(picture);
    let points = 0;
    for (const outline of outlines) points += outline.points.length;
    ui.info.textContent = picture.dataset.width + " × " + picture.dataset.height + " mm · " +
      outlines.length + " " + say("Umrisse", "outlines") + " · " + points + " " + say("Punkte", "points");
    ui.error.hidden = true;
    ui.picture.classList.remove("pg-veraltet");
    markLine(null);
  }

  function fail(error) {
    ui.error.hidden = false;
    ui.error.textContent = (error.line ? say("Zeile ", "Line ") + error.line + ": " : "") + (error.message || String(error));
    // the last good picture stays, greyed out
    ui.picture.classList.add("pg-veraltet");
    markLine(error.line || null);
  }

  // ---------------------------------------------------------------------------------------------
  // The fields a plugin declares, as inputs. A field keeps what was typed while the code changes.

  function showFields(params) {
    const same = JSON.stringify(params) === JSON.stringify(state.params);
    state.params = params;
    if (same) return;

    ui.fields.replaceChildren();
    for (const param of params) {
      const row = element("label", "pg-feld");
      const label = element("span", "", param.label + unit(param));
      if (param.help) label.title = param.help;
      row.appendChild(label);
      row.appendChild(input(param));
      ui.fields.appendChild(row);
    }
    if (params.length === 0) {
      ui.fields.appendChild(element("p", "pg-hinweis", say("Dieses Plugin hat keine Felder.", "This plugin has no fields.")));
    }
  }

  function unit(param) {
    if (param.type === "length") return " (mm)";
    if (param.type === "angle") return " (°)";
    return "";
  }

  function input(param) {
    const current = param.id in state.values ? state.values[param.id] : param.default;

    if (param.type === "bool") {
      const box = element("input");
      box.type = "checkbox";
      box.checked = current === true;
      box.addEventListener("change", () => {
        state.values[param.id] = box.checked;
        drawSoon();
      });
      return box;
    }

    if (param.type === "choice") {
      const list = element("select");
      for (const [key, shown] of Object.entries(param.options)) {
        const option = element("option", "", shown);
        option.value = key;
        list.appendChild(option);
      }
      list.value = current;
      list.addEventListener("change", () => {
        state.values[param.id] = list.value;
        drawSoon();
      });
      return list;
    }

    // numbers and texts: typed freely; a number field takes a formula too
    const field = element("input");
    field.type = "text";
    field.value = String(current);
    if (runtime.isNumberKind(param.type)) field.inputMode = "decimal";
    field.addEventListener("input", () => {
      const typed = field.value.trim();
      if (runtime.isNumberKind(param.type)) {
        const plain = Number(typed.replace(",", "."));
        state.values[param.id] = typed !== "" && Number.isFinite(plain) ? plain : typed;
      } else {
        state.values[param.id] = field.value;
      }
      drawSoon();
    });
    return field;
  }

  // ---------------------------------------------------------------------------------------------
  // The editor: coloured code behind a transparent text field, and the line numbers.

  const WORDS = /^(const|let|var|function|return|if|else|for|of|in|while|new|true|false|null|undefined|export|default|this|typeof)$/;
  const TOKENS = /(\/\/[^\n]*|\/\*[\s\S]*?\*\/)|("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`)|(\b\d+(?:\.\d+)?\b)|((?:cad|pen)\.[A-Za-z]+)|([A-Za-z_$][\w$]*)/g;

  function escape(text) {
    return text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  }

  function colour(source) {
    let out = "";
    let last = 0;
    TOKENS.lastIndex = 0;
    let match;
    while ((match = TOKENS.exec(source))) {
      out += escape(source.slice(last, match.index));
      const [token, comment, string, number, command, word] = match;
      let kind = null;
      if (comment) kind = "kommentar";
      else if (string) kind = "zeichen";
      else if (number) kind = "zahl";
      else if (command) kind = "befehl";
      else if (word && WORDS.test(word)) kind = "wort";
      out += kind ? '<span class="pg-' + kind + '">' + escape(token) + "</span>" : escape(token);
      last = match.index + token.length;
    }
    // a last empty line still takes its height
    return out + escape(source.slice(last)) + "\n";
  }

  function paint() {
    ui.highlight.innerHTML = colour(ui.text.value);
    const lines = ui.text.value.split("\n").length;
    let numbers = "";
    for (let i = 1; i <= lines; i++) numbers += '<div data-line="' + i + '">' + i + "</div>";
    ui.gutter.innerHTML = numbers;
    follow();
  }

  // The coloured code and the numbers scroll with the text field.
  function follow() {
    ui.highlight.style.transform = "translate(" + -ui.text.scrollLeft + "px, " + -ui.text.scrollTop + "px)";
    ui.gutter.style.transform = "translateY(" + -ui.text.scrollTop + "px)";
  }

  function markLine(line) {
    for (const row of ui.gutter.querySelectorAll(".pg-fehlerzeile")) row.classList.remove("pg-fehlerzeile");
    if (line) {
      const row = ui.gutter.querySelector('[data-line="' + line + '"]');
      if (row) row.classList.add("pg-fehlerzeile");
    }
  }

  // ---------------------------------------------------------------------------------------------

  const root = document.getElementById("plugin-playground");
  if (root && data) {
    build(root);
    const asked = new URLSearchParams(location.search).get("p");
    open(asked || data.plugins[0].key);
  }
})();
