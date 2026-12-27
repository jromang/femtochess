// Opens the page's own scripts on a DOM without a browser, over the simulated service of
// device.mjs. Time passes when a test says so: `advance` moves the page's clock and fires its
// timers. Layout, pictures and the drawing on canvases are the smoke test's.
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { Window } from "happy-dom";
import { Device, pairing } from "./device.mjs";

const assets = new URL(process.env.WEB_ASSETS ?? "../../crates/web/assets/", import.meta.url);
const texts = new URL("../../crates/web/assets/locale/", import.meta.url);
const installer = new URL("../installer/", import.meta.url);

// Each page has its own copy of the modules, as in a browser. The service serves three files of
// the installer beside the assets.
registerHooks({
  resolve(specifier, context, next) {
    const tag = /\?page=\d+$/.exec(context.parentURL ?? "")?.[0];
    if (!tag || !specifier.startsWith(".")) return next(specifier, context);
    let url = new URL(specifier, context.parentURL);
    if (!existsSync(url)) url = new URL(url.pathname.split("/").at(-1), installer);
    return next(url.href + tag, context);
  },
});

/** Setting, clearing and firing timers on a clock that only `advance` moves. */
class Clock {
  now = 1000;
  #timers = new Map();
  #next = 1;
  set(action, delay = 0, every = null) {
    this.#timers.set(this.#next, { at: this.now + delay, action, every });
    return this.#next++;
  }
  clear(id) {
    this.#timers.delete(id);
  }
  /** Fires the first timer due by `until`. */
  fire(until) {
    const [id, timer] = [...this.#timers].sort((a, b) => a[1].at - b[1].at || a[0] - b[0])[0] ?? [];
    if (!timer || timer.at > until) return false;
    this.now = Math.max(this.now, timer.at);
    if (timer.every === null) this.#timers.delete(id);
    else timer.at = this.now + timer.every;
    timer.action();
    return true;
  }
  stop() {
    this.#timers.clear();
  }
}

/** A canvas context that takes every call and draws nothing. */
const context = (canvas) =>
  new Proxy({ canvas }, { get: (target, name) => (name in target ? target[name] : () => {}) });

let opened = 0;

export class Page {
  /** The questions asked with `confirm` and `prompt`. */
  asked = [];
  /** What is answered: a value, or a function of the question. */
  answers = { confirm: true, prompt: null };
  /** The files the page offered to download. */
  downloads = [];
  /** What the page wrote to the console. */
  warnings = [];
  /** The errors that the test is about, by their message's id. */
  expected = [];
  clock = new Clock();

  static async open({
    device = new Device(),
    language = process.env.WEB_LANGUAGE ?? "en-US",
    hash = pairing,
    storage = {},
    session = {},
  } = {}) {
    const page = new Page();
    page.device = device;
    page.window = new Window({
      url: `http://127.0.0.1:8647/${hash}`,
      settings: {
        disableCSSFileLoading: true,
        disableJavaScriptFileLoading: true,
        handleDisabledFileLoadingAsSuccess: true,
        navigator: { userAgent: "test" },
      },
    });
    const { window } = page;
    const html = readFileSync(new URL("index.html", assets), "utf8");
    window.document.body.innerHTML = /<body>(.*)<\/body>/s.exec(html)[1];
    for (const [key, value] of Object.entries(storage))
      window.localStorage.setItem(`femto.${key}`, JSON.stringify(value));
    for (const [key, value] of Object.entries(session)) window.sessionStorage.setItem(key, value);
    page.#install(language);
    const code = existsSync(new URL(`${language.slice(0, 2)}.js`, texts))
      ? language.slice(0, 2)
      : "en";
    page.words = (await import(new URL(`${code}.js`, texts))).default;
    opened++;
    await import(new URL(`app.js?page=${opened}`, assets).href);
    // Those that the page loads later are at hand: a test need not wait for the disk.
    for (const view of readdirSync(new URL("views/", assets)))
      await import(new URL(`views/${view}?page=${opened}`, assets).href);
    await page.settle();
    return page;
  }

  #install(language) {
    const { window, device, clock } = this;
    // What happy-dom lacks, or does not do as a browser: its own `add` forgets which option is
    // selected.
    window.HTMLSelectElement.prototype.add = function (option) {
      const index = option.selected ? this.options.length : Math.max(0, this.selectedIndex);
      this.append(option);
      this.selectedIndex = index;
    };
    Object.defineProperty(window.HTMLTableSectionElement.prototype, "rows", {
      get() {
        return this.children;
      },
      configurable: true,
    });
    window.HTMLCanvasElement.prototype.getContext = function () {
      return context(this);
    };
    window.HTMLCanvasElement.prototype.toBlob = (done) => done(new Blob(["png"]));
    const page = this;
    class Socket {
      readyState = 1;
      constructor(url, token) {
        this.url = url;
        this.token = token;
        device.sockets.push(this);
        queueMicrotask(() => {
          if (device.offline || !/^(a{32}|b{32})$/.test(token)) device.drop();
          else device.push();
        });
      }
    }
    class Picture {
      async decode() {}
    }
    function Option(text = "", value = text, _defaultSelected = false, selected = false) {
      const option = window.document.createElement("option");
      option.textContent = text;
      option.value = value;
      option.selected = selected;
      return option;
    }
    class Address extends URL {
      static createObjectURL(blob) {
        page.saved = blob;
        return "blob:femtochess";
      }
      static revokeObjectURL() {}
    }
    window.HTMLAnchorElement.prototype.click = function () {
      page.downloads.push({ name: this.download, blob: page.saved });
    };
    const answer = (kind) => (question, value) => {
      this.asked.push(question);
      const given = this.answers[kind];
      return typeof given === "function" ? given(question, value) : given;
    };
    const globals = {
      window,
      document: window.document,
      location: window.location,
      history: window.history,
      localStorage: window.localStorage,
      sessionStorage: window.sessionStorage,
      getComputedStyle: window.getComputedStyle.bind(window),
      addEventListener: window.addEventListener.bind(window),
      navigator: { language, clipboard: { writeText: async (text) => (this.copied = text) } },
      performance: { now: () => clock.now },
      setTimeout: (action, delay) => clock.set(action, delay),
      clearTimeout: (id) => clock.clear(id),
      setInterval: (action, delay) => clock.set(action, delay, delay),
      clearInterval: (id) => clock.clear(id),
      console: { ...console, warn: (...args) => this.warnings.push(args) },
      confirm: answer("confirm"),
      prompt: answer("prompt"),
      fetch: device.fetch,
      URL: Address,
      WebSocket: Socket,
      Image: Picture,
      Option,
    };
    for (const [name, value] of Object.entries(globals))
      Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
  }

  get document() {
    return this.window.document;
  }
  $(selector) {
    return this.document.querySelector(selector);
  }
  $$(selector) {
    return [...this.document.querySelectorAll(selector)];
  }

  /** Lets what is under way end: requests, promises, and timers already due. */
  async settle() {
    for (let quiet = 0; quiet < 12; quiet++) {
      await new Promise((resolve) => setImmediate(resolve));
      if (this.device.pending || this.clock.fire(this.clock.now)) quiet = 0;
    }
  }

  /** Lets `ms` pass on the page's clock. */
  async advance(ms) {
    const until = this.clock.now + ms;
    while (this.clock.fire(until)) await this.settle();
    this.clock.now = until;
    await this.settle();
  }

  /** Waits for a condition that a file's loading may delay. */
  async until(condition, what) {
    for (let turn = 0; turn < 200; turn++) {
      const value = condition();
      if (value) return value;
      await this.settle();
    }
    assert.fail(`${what}, in: ${this.text("main")} ${this.text("#sheet")}`);
  }

  shown(element) {
    for (let at = element; at; at = at.parentElement) {
      if (at.hidden) return false;
      if (at.tagName === "DIALOG" && !at.open) return false;
    }
    return element.isConnected;
  }

  /** A text of the test, where `{id}` stands for that message in the page's language. */
  said(text) {
    return text.replace(
      /\{([a-z-]+)\}/g,
      (_, id) => this.words[id] ?? assert.fail(`no text ${id}`),
    );
  }

  /** Checks that the texts are read under `selector`, in this order. */
  says(selector, ...texts) {
    const read = this.text(selector);
    let from = 0;
    for (const text of texts) {
      const at = read.indexOf(this.said(text), from);
      assert.ok(at >= 0, `“${text}” is not in: ${read}`);
      from = at + 1;
    }
  }

  text(selector) {
    return this.$$(selector)
      .map((element) => visible(element))
      .join(" ")
      .replace(/\s+/g, " ")
      .trim();
  }

  /** The first button shown whose text or label is `name`; those of an open dialog first. */
  button(called, within = "") {
    const name = this.said(called);
    const matches = this.$$(`${within} button`).filter(
      (b) => (b.textContent === name || b.getAttribute("aria-label") === name) && this.shown(b),
    );
    return matches.find((b) => b.closest("dialog")) ?? matches[0];
  }

  async click(name, within) {
    const button = this.button(name, within);
    assert.ok(button, `no button “${name}” in: ${this.text("body")}`);
    assert.ok(!button.disabled, `the button “${name}” is disabled`);
    button.click();
    await this.settle();
  }

  async square(...names) {
    for (const name of names) {
      this.$$("#board .square")
        .find((s) => s.getAttribute("aria-label").startsWith(name))
        .click();
      await this.settle();
    }
  }

  /** The field with this label, or this placeholder. */
  field(called, within = "") {
    const name = this.said(called);
    const byLabel = this.$$(`${within} label`)
      .filter((label) => this.shown(label))
      .find((label) => [...label.childNodes].some((n) => n.nodeType === 3 && n.data === name));
    const field =
      byLabel?.querySelector("input, select, textarea") ??
      this.$$(`${within} [aria-label="${name}"]`).find((f) => this.shown(f));
    assert.ok(field, `no field “${name}” in: ${this.text("body")}`);
    return field;
  }

  /** Select a player-named option even when its value is an internal index. */
  async selectLabel(name, label) {
    const field = this.field(name);
    const option = [...field.options].find((item) => item.textContent === label);
    assert.ok(option, `no option “${label}” for ${name}`);
    await this.fill(field, option.value);
  }

  async fill(name, value, within) {
    const field = typeof name === "string" ? this.field(name, within) : name;
    if (field.type === "checkbox") field.checked = value;
    else field.value = value;
    field.dispatchEvent(new this.window.Event("input", { bubbles: true }));
    field.dispatchEvent(new this.window.Event("change", { bubbles: true }));
    await this.settle();
  }

  async attach(field, ...files) {
    Object.defineProperty(field, "files", { value: files, configurable: true });
    field.dispatchEvent(new this.window.Event("change", { bubbles: true }));
    await this.settle();
  }

  /** Stops the page: no timer of it fires any more. */
  close() {
    this.clock.stop();
  }
}

function visible(element) {
  if (element.hidden || (element.tagName === "DIALOG" && !element.open)) return "";
  if (["SELECT", "DATALIST"].includes(element.tagName)) return "";
  if (!element.children.length) return element.textContent;
  return [...element.childNodes]
    .map((child) =>
      child.nodeType === 3 ? child.data : child.nodeType === 1 ? visible(child) : "",
    )
    .join(" ");
}
