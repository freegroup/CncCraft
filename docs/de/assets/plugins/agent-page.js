// The "agent.md" box on the plugin pages: one click puts the guide for AI agents (the same text the
// program's plugin window copies) on the clipboard.
(function () {
  "use strict";

  const guide = window.PLUGIN_AGENT_MD;
  const english = document.documentElement.lang === "en";
  const say = (de, en) => (english ? en : de);

  // The clipboard API needs a secure page; where it is missing or refused, a hidden text area and
  // the old copy command do the same.
  async function copy(text) {
    if (navigator.clipboard && window.isSecureContext) {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch (error) {
        // fall through to the old way
      }
    }
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    let done = false;
    try {
      done = document.execCommand("copy");
    } catch (error) {
      done = false;
    }
    area.remove();
    return done;
  }

  for (const button of document.querySelectorAll("[data-agent-md]")) {
    const status = button.parentElement.querySelector(".agent-status");
    button.addEventListener("click", async () => {
      const done = guide ? await copy(guide) : false;
      if (status) {
        status.textContent = done
          ? say("✓ In der Zwischenablage", "✓ On the clipboard")
          : say("Kopieren ging nicht – bitte „agent.md ansehen“ öffnen und den Text kopieren.", "Copying did not work – open “View agent.md” and copy the text.");
      }
    });
  }
})();
