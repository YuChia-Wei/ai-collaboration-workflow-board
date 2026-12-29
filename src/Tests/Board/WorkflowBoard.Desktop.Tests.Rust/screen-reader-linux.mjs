// DT-05. Read the output of Orca and the text actually accepted by eSpeak NG.
// Always run via accessibility-linux.mjs, in its disposable display and HOME.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import { thenStandalone, until, visible, xdo } from "./x11-linux.mjs";

function inspectSpeech(log, synth, product) {
  assert.match(log, /Using speech server factory: speechdispatcherfactory/);
  assert.doesNotMatch(log, /Speech Dispatcher service failed to connect/);
  const spoken = [...log.matchAll(/SPEECH OUTPUT: '([^']*)' \{/g)].map(m => m[1]);
  const error = "產品名稱須為 1 至 160 個字元。";
  const saved = "已確認操作 · 登錄修訂 1";
  const one = text => assert.equal(spoken.filter(line => line.includes(text)).length, 1, text);
  one(error);
  one(saved);
  // Inspect Orca's speech decisions in order, ignoring modifier and key echoes.
  let last = -1;
  for (const text of ["本機工作區", "建立產品", "產品名稱 entry", "160 個字元。可用", error, saved,
    "搜尋產品名稱或識別碼", "向下鍵移至第一筆", product, "變更產品名稱 button", "F2", "escape", "變更產品名稱 button"]) {
    last = spoken.findIndex((line, i) => i > last && line.includes(text));
    assert.ok(last >= 0, "Missing speech in sequence: " + text + " in " + JSON.stringify(spoken));
  }
  assert.match(synth, /set_language_and_voice zh-tw\b/);
  assert.doesNotMatch(synth, /Error selecting language/);
  const messages = [...synth.matchAll(/Requested data: \|<speak>(.*?)<\/speak>\|/gs)]
    .map(m => m[1].replaceAll(/<[^>]*>/g, "").replaceAll(/\s+/g, " "));
  for (const text of ["產品名稱 entry", error, saved, "搜尋產品名稱或識別碼", product]) {
    assert.ok(messages.some(line => line.includes(text)), "eSpeak did not receive " + text);
  }
  assert.equal(messages.filter(line => line.includes(error)).length, 1);
  assert.ok(messages.some(line => /Clinic [a-f0-9-]{36} 登錄修訂 1/.test(line)), "missing selection identity");
}

export async function exerciseReader(exe, stored) {
  const home = process.env.HOME;
  const config = join(home, "speech");
  const logs = join(home, "logs");
  const socket = join(home, "voice.sock");
  const transcript = join(home, "orca.txt");
  mkdirSync(join(config, "modules"), { recursive: true });
  mkdirSync(logs);
  writeFileSync(join(config, "modules/espeak.conf"), "Debug 1\n", { flag: "wx" });
  // ALSA's null sink consumes the output without playing anything on the host.
  writeFileSync(join(config, "speechd.conf"), [
    'AddModule "espeak-ng" "sd_espeak-ng" "espeak.conf"', 'DefaultModule espeak-ng',
    'DefaultLanguage "zh"', 'AudioOutputMethod "alsa"', 'AudioALSADevice "null"', 'DisableAutoSpawn', ""
  ].join("\n"), { flag: "wx" });
  const running = [];
  const env = { ...process.env, SPEECHD_CMD: "/bin/false", SPEECHD_ADDRESS: "unix_socket:" + socket,
    LC_ALL: "zh_TW.UTF-8", LANGUAGE: "C" };
  function start(name, args) {
    const process = spawn(name, args, { env, stdio: ["ignore", "ignore", "inherit"] });
    const child = { process, exit: once(process, "exit") };
    running.unshift(child);
    return child;
  }
  async function stop(child) {
    if (child.process.exitCode !== null || child.process.signalCode) return;
    child.process.kill();
    const slow = await Promise.race([child.exit, wait(3500, false, { ref: false })]);
    if (!slow) {
      child.process.kill("SIGKILL");
      await child.exit;
      throw new Error("Could not stop " + child.process.spawnfile);
    }
  }
  try {
    const dispatcher = start("speech-dispatcher", ["-s", "-c", "unix_socket", "-S", socket, "-C", config,
      "-m", env.BOARD_SPEECH_MODULES || "/usr/lib/speech-dispatcher-modules", "-t", "0",
      "-P", join(home, "voice.pid"), "-L", logs]);
    const wm = start("xfwm4", ["--compositor=off"]);
    await until("private speech dispatcher", () => existsSync(socket));
    const reader = start("orca", ["--disable=braille", "--enable=speech", "--debug-file", transcript]);
    await until("Orca", () => {
      assert.equal(reader.process.exitCode, null);
      return existsSync(transcript) && readFileSync(transcript, "utf8").includes("Screen reader on.");
    });
    await wait(450);
    assert.equal(dispatcher.process.exitCode, null);
    assert.equal(wm.process.exitCode, null);
    const app = start(exe, ["--data-dir", join(home, "workspace")]);
    const id = await until("board", () => visible(app.process.pid)[0]);
    const caption = () => xdo("getwindowname", id);
    xdo("windowfocus", "--sync", id);
    await until("workspace", () => caption().includes("本機工作區"));
    await wait(800);
    thenStandalone(app.process.pid, false);
    const key = async shortcut => {
      assert.equal(app.process.exitCode, null);
      assert.equal(reader.process.exitCode, null);
      assert.equal(xdo("getactivewindow"), id);
      xdo("key", "--delay", "100", shortcut);
      await wait(700);
    };
    await key("ctrl+n");
    assert.equal(caption(), "建立產品 · Workflow Board");
    await key("KP_Enter"); // Orca's Where Am I command, not a form submit
    assert.equal(caption(), "建立產品 · Workflow Board");
    await key("ctrl+Return");
    assert.equal(caption(), "請核對 · 建立產品 · Workflow Board");
    stored(null);
    xdo("type", "--delay", "85", "Clinic");
    await until("corrected name", () => caption() === "建立產品 · Workflow Board");
    await key("ctrl+Return");
    const product = caption();
    assert.match(product, /^Clinic · [a-f0-9]{8}…[a-f0-9]{4} · Workflow Board$/);
    stored("Clinic");
    await key("ctrl+f");
    await key("Down");
    await key("Return");
    assert.equal(caption(), product);
    await key("F2");
    assert.match(caption(), /^變更產品名稱 · /);
    xdo("type", "--delay", "85", "Draft");
    await key("Escape");
    assert.equal(caption(), product);
    await key("KP_Enter");
    assert.equal(caption(), product, "Where Am I must not activate the focused rename button");
    xdo("key", "alt+F4");
    assert.deepEqual(await Promise.race([app.exit, wait(5000, "timeout", { ref: false })]), [0, null]);
    stored("Clinic");
    await stop(reader);
    await stop(dispatcher);
    inspectSpeech(readFileSync(transcript, "utf8"), readFileSync(join(logs, "espeak-ng.log"), "utf8"), "Clinic");
    console.log("PASS DT-05 Orca and eSpeak NG zh-tw, name instructions, one error, confirmation, search, selection and cancel");
  } finally {
    for (const child of running) await stop(child);
  }
}
