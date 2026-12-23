// Runs inside the app (debug builds, OATS_DEBUG_SCRIPT). Clicks through the main flow.
(async () => {
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (what, f, ms = 60000) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) { const v = f(); if (v) return v; }
    throw new Error("timed out: " + what);
  };
  const label = (e) => (e.getAttribute("aria-label") ?? "") + "|" + e.textContent.trim();
  const button = (text) => [...document.querySelectorAll("button")].find((e) => !e.disabled && label(e).split("|").some((l) => l.startsWith(text)));
  const click = async (text) => (await until(text, () => button(text))).click();
  const row = (text) => [...document.querySelectorAll(".note")].find((e) => e.textContent.includes(text));
  const type = (el, value) => { el.value = value; el.dispatchEvent(new Event("input", { bubbles: true })); };
  // The mock logs questions, so this is how e2e.sh learns when to take a picture.
  const shot = async (name) => { await sleep(500); await invoke("ask", { question: "SHOT " + name }); await sleep(1800); };
  try {
    await sleep(3000);
    await click("Sign in to Granola");
    await until("notes", () => row("Weekly sync"));
    await until("folders", () => button("Customer calls"));
    await shot("home");
    await click("My notes");
    await until("only my notes", () => row("1:1 with Grace") && !row("Weekly sync"));
    await click("Search");
    type(await until("search", () => document.querySelector("dialog input")), "weekly");
    await until("search result", () => document.querySelector("dialog .note"));
    await shot("search");
    document.querySelector("dialog .note").click();
    await until("summary", () => document.querySelector(".prose strong"));
    if (document.querySelector(".prose img")) throw new Error("unsafe HTML survived");
    await shot("enhanced");
    type(document.querySelector("form input"), "What did we decide?");
    await sleep(100);
    await click("Ask");
    await until("answer", () => [...document.querySelectorAll(".turns .prose")].length);
    await shot("chat");
    await click("Close chat");
    await click("Transcript");
    await until("bubbles", () => document.querySelectorAll("li.me").length === 2);
    await shot("transcript");
    await click("Home");
    await click("New note");
    type(await until("notes", () => document.querySelector("textarea")), "- Budget approved\n- Follow up with Grace");
    type(document.querySelector("input.title"), "Kickoff call");
    await shot("live-notes");
    await click("Transcript");
    await until("their speech", () => document.querySelector("li:not(.me)"));
    await until("my speech", () => document.querySelector("li.me"));
    await shot("live-transcript");
    await click("Stop and send to Granola");
    await until("note in Granola", () => button("Open in Granola"));
    await click("My notes");
    await until("notes in Granola", () => document.querySelector(".prose")?.textContent.includes("Budget approved"));
    await shot("uploaded");
    await click("Home");
    await click("Settings");
    await until("account", () => document.body.textContent.includes("ada@example.com"));
    await shot("settings");
    await click("Sign out");
    await until("signed out", () => button("Sign in to Granola"));
  } catch (e) {
    document.body.insertAdjacentHTML("afterbegin", "<pre id=fail style='position:fixed;z-index:9;background:#fff;color:#000'></pre>");
    document.getElementById("fail").textContent = "FAIL " + e;
  }
})();
