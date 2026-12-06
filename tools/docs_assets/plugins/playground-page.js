// The playground: a full-window page to write and try plugins, like the code playgrounds on the web.
// The code on the left (Monaco, the editor of VS Code; a plain editor when it can't be loaded), the
// picture on the right with the fields and the board below it, and the console along the bottom:
// errors and what the plugin writes with console.log. Every change runs the plugin again a moment
// after the last key press; an error is marked at its line in the code.

(function () {
  "use strict";

  const runtime = window.PluginRuntime;
  const data = window.PLUGIN_GALLERY;
  const english = runtime.language() === "en";
  const say = (de, en) => (english ? en : de);

  const STORE = "cnccraft-playground-";
  const BLANK = "vorlage";
  const MONACO = "https://cdn.jsdelivr.net/npm/monaco-editor@0.52.2/min";

  const state = {
    key: null,            // which plugin is open
    original: "",         // its code as the gallery has it
    params: [],           // the fields it declares
    values: {},           // what the fields hold (numbers, formulas, texts, true/false)
    board: { platte_b: 300, platte_l: 200, platte_d: 18 },
    run: 0,               // counts the runs, so a late answer of an older one is dropped
    timer: null,
    editor: null,         // see makeMonaco / makePlainEditor
  };

  function element(tag, className, content) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (content !== undefined) node.textContent = content;
    return node;
  }

  // =============================================================================================
  // The page

  const ui = {};

  function build(root) {
    // ---- the bar on top
    const bar = element("header", "pg-oben");
    const home = element("a", "pg-marke");
    home.href = root.dataset.home;
    const logo = element("img");
    logo.src = root.dataset.logo;
    logo.alt = "";
    home.appendChild(logo);
    home.appendChild(element("span", "", "CncCraft"));
    bar.appendChild(home);
    bar.appendChild(element("h1", "pg-titel", say("Plugin-Playground", "Plugin playground")));

    ui.choose = element("select", "pg-wahl");
    ui.choose.setAttribute("aria-label", "Plugin");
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

    bar.appendChild(element("span", "pg-luecke"));
    ui.reset = button(say("Zurücksetzen", "Reset"), say("Die eigenen Änderungen verwerfen", "Throw your changes away"));
    ui.copy = button(say("Kopieren", "Copy"), say("Den Code in die Zwischenablage kopieren", "Copy the code to the clipboard"));
    ui.share = button(say("Link teilen", "Share link"), say("Einen Link mit diesem Code in die Zwischenablage kopieren", "Copy a link with this code to the clipboard"));
    ui.download = button(say("Herunterladen", "Download"), say("Als .js-Datei speichern, für den Plugin-Ordner von CncCraft", "Save as a .js file for CncCraft's plugin folder"));
    ui.download.classList.add("pg-haupt");
    for (const b of [ui.reset, ui.copy, ui.share, ui.download]) bar.appendChild(b);
    const links = element("nav", "pg-links");
    links.appendChild(link(say("Galerie", "Gallery"), root.dataset.gallery));
    links.appendChild(link(say("Befehle", "Commands"), root.dataset.commands));
    bar.appendChild(links);
    root.appendChild(bar);

    // ---- the code and the picture side by side
    const split = element("div", "pg-teilung");
    ui.editorBox = element("section", "pg-links-seite");
    ui.editorBox.setAttribute("aria-label", say("Code des Plugins", "The plugin's code"));
    ui.drag = element("div", "pg-trenner");
    ui.drag.title = say("Ziehen, um die Breite zu ändern", "Drag to change the width");
    const right = element("section", "pg-rechts-seite");

    ui.picture = element("div", "pg-bild");
    ui.icon = element("div", "pg-icon");
    ui.icon.title = say("Das Icon in der Palette", "The icon in the palette");
    ui.size = element("div", "pg-groesse");
    ui.status = element("div", "pg-status");
    const stage = element("div", "pg-buehne");
    stage.appendChild(ui.picture);
    stage.appendChild(ui.icon);
    stage.appendChild(ui.size);
    stage.appendChild(ui.status);
    right.appendChild(stage);

    // the tabs below the picture
    const tabs = element("div", "pg-reiter");
    const pages = element("div", "pg-reiter-inhalt");
    ui.fields = element("div", "pg-felder");
    const boardPage = element("div", "pg-felder");
    boardPage.appendChild(boardFields());
    boardPage.appendChild(element("p", "pg-hinweis", say(
      "Zahlenfelder nehmen auch Formeln wie platte_d oder platte_b / 2 – das Plugin bekommt nur die Zahl.",
      "Number fields also take formulas like platte_d or platte_b / 2 – the plugin only gets the number.")));
    ui.tabs = {};
    for (const [key, label, page] of [["fields", say("Felder", "Fields"), ui.fields], ["board", say("Werkstück", "Workpiece"), boardPage]]) {
      const tab = element("button", "pg-reiter-knopf", label);
      tab.type = "button";
      tab.addEventListener("click", () => showTab(key));
      tabs.appendChild(tab);
      page.hidden = true;
      pages.appendChild(page);
      ui.tabs[key] = { tab: tab, page: page, label: label };
    }
    right.appendChild(tabs);
    right.appendChild(pages);

    split.appendChild(ui.editorBox);
    split.appendChild(ui.drag);
    split.appendChild(right);
    root.appendChild(split);

    // ---- the console along the bottom
    const console_ = element("section", "pg-konsole");
    const head = element("div", "pg-konsole-kopf");
    ui.consoleTitle = element("strong", "", say("Konsole", "Console"));
    head.appendChild(ui.consoleTitle);
    head.appendChild(element("span", "pg-hinweis", say("Fehler und was das Plugin mit console.log schreibt – ein Klick geht zur Zeile", "Errors and what the plugin writes with console.log – a click goes to the line")));
    console_.appendChild(head);
    ui.console = element("div", "pg-konsole-liste");
    console_.appendChild(ui.console);
    root.appendChild(console_);
    showTab("fields");
    wire(split);
  }

  function button(label, title) {
    const b = element("button", "pg-knopf", label);
    b.type = "button";
    b.title = title;
    return b;
  }

  function link(label, href) {
    const a = element("a", "", label);
    a.href = href;
    return a;
  }

  function showTab(key) {
    for (const [name, tab] of Object.entries(ui.tabs)) {
      tab.page.hidden = name !== key;
      tab.tab.classList.toggle("aktiv", name === key);
    }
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

  function wire(split) {
    ui.choose.addEventListener("change", () => open(ui.choose.value, null));
    ui.reset.addEventListener("click", () => {
      forget();
      state.editor.setValue(state.original);
    });
    ui.copy.addEventListener("click", () => copy(state.editor.getValue(), ui.copy));
    ui.share.addEventListener("click", () => {
      const address = location.origin + location.pathname + "?p=" + encodeURIComponent(state.key) + "#code=" + pack(state.editor.getValue());
      copy(address, ui.share);
    });
    ui.download.addEventListener("click", () => {
      const file = new Blob([state.editor.getValue()], { type: "text/javascript" });
      const a = document.createElement("a");
      a.href = URL.createObjectURL(file);
      a.download = (state.key === BLANK ? "mein-plugin" : state.key) + ".js";
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    });

    // the divider between code and picture can be dragged
    ui.drag.addEventListener("pointerdown", (down) => {
      ui.drag.setPointerCapture(down.pointerId);
      const move = (event) => {
        const box = split.getBoundingClientRect();
        const share = Math.min(0.8, Math.max(0.25, (event.clientX - box.left) / box.width));
        split.style.setProperty("--links", share * 100 + "%");
        if (state.editor) state.editor.layout();
      };
      const up = () => {
        ui.drag.removeEventListener("pointermove", move);
        ui.drag.removeEventListener("pointerup", up);
      };
      ui.drag.addEventListener("pointermove", move);
      ui.drag.addEventListener("pointerup", up);
    });
    window.addEventListener("resize", () => state.editor && state.editor.layout());
  }

  async function copy(text, button) {
    const before = button.textContent;
    try {
      await navigator.clipboard.writeText(text);
      button.textContent = say("Kopiert ✓", "Copied ✓");
    } catch (error) {
      button.textContent = say("Nicht möglich", "Not possible");
    }
    setTimeout(() => (button.textContent = before), 1500);
  }

  // A text as it goes into a link, and back.
  function pack(text) {
    const bytes = new TextEncoder().encode(text);
    let binary = "";
    for (const b of bytes) binary += String.fromCharCode(b);
    return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  }
  function unpack(packed) {
    const binary = atob(packed.replace(/-/g, "+").replace(/_/g, "/"));
    const bytes = Uint8Array.from(binary, (c) => c.charCodeAt(0));
    return new TextDecoder().decode(bytes);
  }

  // =============================================================================================
  // Opening a plugin, and keeping the changes in the browser

  function open(key, shared) {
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
    state.editor.setValue(shared || kept || state.original);
  }

  function keep(code) {
    try {
      if (code === state.original) localStorage.removeItem(STORE + state.key);
      else localStorage.setItem(STORE + state.key, code);
    } catch (error) {
      // a browser that keeps nothing: the changes live as long as the page
    }
  }

  function forget() {
    try {
      localStorage.removeItem(STORE + state.key);
    } catch (error) {
      // nothing kept anyway
    }
  }

  // =============================================================================================
  // Running: declare the fields, work the values out, draw.

  function changed() {
    keep(state.editor.getValue());
    ui.status.textContent = say("rechnet …", "running …");
    clearTimeout(state.timer);
    state.timer = setTimeout(runNow, 300);
  }

  function drawSoon() {
    clearTimeout(state.timer);
    state.timer = setTimeout(drawNow, 150);
  }

  // Declare (the fields and the icon), then draw. What the plugin writes to the console while it
  // declares itself and while it draws is shown together.
  async function runNow() {
    const run = ++state.run;
    const source = state.editor.getValue();
    try {
      const declared = await runtime.declare(source);
      if (run !== state.run) return;
      showIcon(declared.icon);
      showFields(declared.params);
      await drawNow(declared.logs);
    } catch (error) {
      if (run === state.run) fail(error, []);
    }
  }

  async function drawNow(earlier) {
    const run = ++state.run;
    const before = earlier || [];
    try {
      const values = runtime.workedOut(state.params, state.values, state.board);
      const outlines = await runtime.draw(state.editor.getValue(), values);
      if (run !== state.run) return;
      show(outlines);
      report(before.concat(outlines.logs || []), null);
    } catch (error) {
      if (run === state.run) fail(error, before);
    }
  }

  function show(outlines) {
    const picture = runtime.svg(outlines, { origin: true });
    ui.picture.replaceChildren(picture);
    ui.picture.classList.remove("pg-veraltet");
    let points = 0;
    for (const outline of outlines) points += outline.points.length;
    ui.size.textContent = picture.dataset.width + " × " + picture.dataset.height + " mm · " +
      outlines.length + " " + say("Umrisse", "outlines") + " · " + points + " " + say("Punkte", "points");
    ui.status.textContent = "";
    ui.status.className = "pg-status";
  }

  function fail(error, earlier) {
    // the last good picture stays, greyed out
    ui.picture.classList.add("pg-veraltet");
    const message = error.message || String(error);
    const where = error.line ? say("Zeile ", "Line ") + error.line + ": " : "";
    ui.status.textContent = "⚠ " + where + message;
    ui.status.className = "pg-status pg-fehlerhaft";
    const logs = earlier.concat(error.logs || []);
    report(logs, { line: error.line || null, message: message });
  }

  // The console: what was written, then the error if there is one. The error is marked in the code.
  function report(logs, error) {
    state.editor.mark(error && error.line ? [error] : []);
    ui.console.replaceChildren();
    const rows = logs.map((log) => ({ kind: log.kind, line: log.line, text: log.text }));
    if (error) rows.push({ kind: "fehler", line: error.line, text: error.message });
    ui.consoleTitle.textContent = say("Konsole", "Console") + (rows.length ? " (" + rows.length + ")" : "");
    ui.consoleTitle.classList.toggle("pg-rot", Boolean(error));
    if (rows.length === 0) {
      ui.console.appendChild(element("div", "pg-konsole-leer", say("Nichts geschrieben. Tipp: console.log(wert) im Code zeigt hier, was gerechnet wird.", "Nothing written. Tip: console.log(value) in the code shows here what is worked out.")));
      return;
    }
    for (const row of rows) {
      const line = element("button", "pg-zeile pg-art-" + row.kind);
      line.type = "button";
      line.appendChild(element("span", "pg-zeile-nr", row.line ? say("Zeile ", "Line ") + row.line : ""));
      line.appendChild(element("span", "pg-zeile-text", row.text));
      if (row.line) line.addEventListener("click", () => state.editor.goTo(row.line));
      ui.console.appendChild(line);
    }
  }

  // ---------------------------------------------------------------------------------------------
  // The icon, drawn as the program draws it: on a grid of 24 points around the middle, y down.

  function showIcon(strokes) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "-13 -13 26 26");
    for (const stroke of strokes || []) {
      const points = stroke.points.map((p) => p[0].toFixed(2) + "," + p[1].toFixed(2)).join(" ");
      let node;
      if (stroke.kind === "node") {
        node = document.createElementNS(ns, "rect");
        const [x, y] = stroke.points[0];
        node.setAttribute("x", x - 1.5);
        node.setAttribute("y", y - 1.5);
        node.setAttribute("width", 3);
        node.setAttribute("height", 3);
      } else if (stroke.kind === "line" || stroke.kind === "dashed") {
        node = document.createElementNS(ns, "polyline");
        node.setAttribute("points", points);
      } else {
        node = document.createElementNS(ns, "polygon");
        node.setAttribute("points", points);
      }
      node.setAttribute("class", "icon-" + stroke.kind);
      svg.appendChild(node);
    }
    ui.icon.replaceChildren(svg);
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
      for (const [key, shown] of param.options) {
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

  // =============================================================================================
  // The editor: Monaco when it can be loaded, else a plain one. Both offer the same few calls:
  // getValue, setValue, mark(problems), goTo(line), layout().

  // What a plugin can call, for the suggestions while typing.
  const COMMANDS = {
    cad: [
      ["polygon", 'polygon("${1:name}", [${2:[0, 0], [10, 0], [10, 10]}])', say("Ein geschlossener Umriss. Punkte: [x, y], { x, y, tension } oder { x, y, in, out }.", "A closed outline. Points: [x, y], { x, y, tension } or { x, y, in, out }.")],
      ["polyline", 'polyline("${1:name}", [${2:[0, 0], [10, 0]}])', say("Eine offene Linie.", "An open line.")],
      ["circle", 'circle("${1:name}", ${2:0}, ${3:0}, ${4:10})', say("Ein Kreis: Name, Mitte x und y, Radius.", "A circle: name, middle x and y, radius.")],
      ["slot", 'slot("${1:name}", ${2:0}, ${3:0}, ${4:20}, ${5:0}, ${6:3})', say("Ein Langloch: Name, die Mitten der beiden runden Enden (x0, y0, x1, y1), Radius.", "A slot: name, the middles of its two round ends (x0, y0, x1, y1), radius.")],
    ],
    pen: [
      ["solid", "solid(${1:points})", say("Gefüllt, mit Umriss.", "Filled, with its outline.")],
      ["hollow", "hollow(${1:points})", say("Als Loch: schlicht gefüllt.", "As a hole: plainly filled.")],
      ["outline", "outline(${1:points})", say("Nur der geschlossene Umriss.", "The closed outline only.")],
      ["line", "line(${1:points})", say("Eine offene Linie.", "An open line.")],
      ["dashed", "dashed(${1:points})", say("Eine gestrichelte Linie.", "A dashed line.")],
      ["node", "node(${1:x}, ${2:y})", say("Ein kleines Quadrat.", "A small square.")],
      ["dot", "dot(${1:x}, ${2:y})", say("Ein Punkt.", "A dot.")],
      ["disc", "disc(${1:x}, ${2:y}, ${3:r})", say("Die Punkte eines Kreises.", "The points of a circle.")],
      ["ellipse", "ellipse(${1:x}, ${2:y}, ${3:rx}, ${4:ry})", say("Die Punkte einer Ellipse.", "The points of an ellipse.")],
      ["polygon", "polygon(${1:n}, ${2:r}, ${3:0}, ${4:0})", say("Die Punkte eines regelmäßigen Vielecks.", "The points of a regular polygon.")],
      ["rrect", "rrect(${1:x}, ${2:y}, ${3:w}, ${4:h}, ${5:r})", say("Die Punkte eines Rechtecks mit runden Ecken.", "The points of a rectangle with round corners.")],
    ],
  };

  function makeMonaco(box, monaco) {
    const dark = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
    const editor = monaco.editor.create(box, {
      language: "javascript",
      theme: dark ? "vs-dark" : "vs",
      automaticLayout: true,
      fontSize: 13.5,
      minimap: { enabled: false },
      scrollBeyondLastLine: false,
      tabSize: 2,
      fixedOverflowWidgets: true,
    });
    monaco.languages.typescript.javascriptDefaults.setCompilerOptions({ target: 99, module: 99, allowNonTsExtensions: true });
    // only real mistakes, no hints about types: a plugin is plain JavaScript
    monaco.languages.typescript.javascriptDefaults.setDiagnosticsOptions({ noSuggestionDiagnostics: true });

    // suggestions after "cad." and "pen."
    monaco.languages.registerCompletionItemProvider("javascript", {
      triggerCharacters: ["."],
      provideCompletionItems(model, position) {
        const before = model.getLineContent(position.lineNumber).slice(0, position.column - 1);
        const match = /\b(cad|pen)\.(\w*)$/.exec(before);
        if (!match) return { suggestions: [] };
        const word = model.getWordUntilPosition(position);
        const range = { startLineNumber: position.lineNumber, endLineNumber: position.lineNumber, startColumn: word.startColumn, endColumn: word.endColumn };
        return {
          suggestions: COMMANDS[match[1]].map(([name, insert, doc]) => ({
            label: name,
            kind: monaco.languages.CompletionItemKind.Method,
            insertText: insert,
            insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
            documentation: doc,
            range: range,
          })),
        };
      },
    });

    editor.onDidChangeModelContent(changed);
    return {
      getValue: () => editor.getValue(),
      setValue: (text) => editor.setValue(text),
      layout: () => editor.layout(),
      goTo(line) {
        editor.revealLineInCenter(line);
        editor.setPosition({ lineNumber: line, column: 1 });
        editor.focus();
      },
      mark(list) {
        const model = editor.getModel();
        monaco.editor.setModelMarkers(model, "plugin", list.filter((p) => p.line).map((p) => ({
          startLineNumber: p.line,
          endLineNumber: p.line,
          startColumn: model.getLineFirstNonWhitespaceColumn(p.line) || 1,
          endColumn: model.getLineMaxColumn(p.line),
          message: p.message,
          severity: monaco.MarkerSeverity.Error,
        })));
      },
    };
  }

  // The plain editor: coloured code behind a transparent text field, with line numbers.
  function makePlainEditor(box) {
    const editor = element("div", "pg-schlicht");
    const gutter = element("div", "pg-zeilen");
    const code = element("div", "pg-code");
    const colours = element("pre", "pg-farbe");
    colours.setAttribute("aria-hidden", "true");
    const text = element("textarea", "pg-text");
    text.spellcheck = false;
    text.setAttribute("autocapitalize", "off");
    code.appendChild(colours);
    code.appendChild(text);
    editor.appendChild(gutter);
    editor.appendChild(code);
    box.appendChild(editor);

    const WORDS = /^(const|let|var|function|return|if|else|for|of|in|while|new|true|false|null|undefined|export|default|this|typeof)$/;
    const TOKENS = /(\/\/[^\n]*|\/\*[\s\S]*?\*\/)|("(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'|`(?:[^`\\]|\\.)*`)|(\b\d+(?:\.\d+)?\b)|((?:cad|pen)\.[A-Za-z]+)|([A-Za-z_$][\w$]*)/g;
    const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

    function paint() {
      let out = "";
      let last = 0;
      let match;
      TOKENS.lastIndex = 0;
      while ((match = TOKENS.exec(text.value))) {
        out += escape(text.value.slice(last, match.index));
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
      colours.innerHTML = out + escape(text.value.slice(last)) + "\n";
      let numbers = "";
      const lines = text.value.split("\n").length;
      for (let i = 1; i <= lines; i++) numbers += '<div data-line="' + i + '">' + i + "</div>";
      gutter.innerHTML = numbers;
      follow();
    }
    function follow() {
      colours.style.transform = "translate(" + -text.scrollLeft + "px, " + -text.scrollTop + "px)";
      gutter.style.transform = "translateY(" + -text.scrollTop + "px)";
    }

    text.addEventListener("input", () => {
      paint();
      changed();
    });
    text.addEventListener("scroll", follow);
    text.addEventListener("keydown", (event) => {
      if (event.key === "Tab" && !event.shiftKey) {
        event.preventDefault();
        text.setRangeText("  ", text.selectionStart, text.selectionEnd, "end");
        text.dispatchEvent(new Event("input"));
      }
    });

    return {
      getValue: () => text.value,
      setValue(value) {
        text.value = value;
        paint();
        changed();
      },
      layout() {},
      goTo(line) {
        const lines = text.value.split("\n");
        let at = 0;
        for (let i = 0; i < line - 1 && i < lines.length; i++) at += lines[i].length + 1;
        text.focus();
        text.setSelectionRange(at, at);
      },
      mark(list) {
        for (const row of gutter.querySelectorAll(".pg-fehlerzeile")) row.classList.remove("pg-fehlerzeile");
        for (const problem of list) {
          const row = problem.line && gutter.querySelector('[data-line="' + problem.line + '"]');
          if (row) row.classList.add("pg-fehlerzeile");
        }
      },
    };
  }

  // Load Monaco from the CDN; resolves to null when it can't be had (offline, blocked).
  function loadMonaco() {
    return new Promise((resolve) => {
      const give = setTimeout(() => resolve(null), 8000);
      const script = document.createElement("script");
      script.src = MONACO + "/vs/loader.js";
      script.onerror = () => {
        clearTimeout(give);
        resolve(null);
      };
      script.onload = () => {
        // Monaco's own workers come from the CDN as well
        window.MonacoEnvironment = {
          getWorkerUrl: () => "data:text/javascript;charset=utf-8," + encodeURIComponent(
            "self.MonacoEnvironment = { baseUrl: '" + MONACO + "/' }; importScripts('" + MONACO + "/vs/base/worker/workerMain.js');"),
        };
        window.require.config({ paths: { vs: MONACO + "/vs" } });
        window.require(["vs/editor/editor.main"], () => {
          clearTimeout(give);
          resolve(window.monaco);
        }, () => {
          clearTimeout(give);
          resolve(null);
        });
      };
      document.head.appendChild(script);
    });
  }

  // =============================================================================================

  async function start() {
    const root = document.getElementById("plugin-playground");
    if (!root || !data) return;
    build(root);
    ui.status.textContent = say("lädt …", "loading …");

    const monaco = await loadMonaco();
    state.editor = monaco ? makeMonaco(ui.editorBox, monaco) : makePlainEditor(ui.editorBox);

    const asked = new URLSearchParams(location.search).get("p");
    let shared = null;
    const hash = /#code=([\w-]+)/.exec(location.hash);
    if (hash) {
      try {
        shared = unpack(hash[1]);
      } catch (error) {
        shared = null;
      }
    }
    open(asked || data.plugins[0].key, shared);
  }

  start();
})();
