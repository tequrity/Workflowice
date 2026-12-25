// App check on the Android emulator: drives the app's WebView over the DevTools protocol the way a finger would:
// creates a profile, writes in the chat, walks the bottom-bar sections. Run by ./Workflowice.sh android test, with the
// app already running on the emulator; the data is made up. Environment: SHOTS is the screenshot directory
// (docs/img; Ukrainian pictures go to its uk/), PHASE is one of:
// - fresh: a clean phone;
// - update: after an in-place update, the profile and the entry survive;
// - hub: after update, the phone connects to the PC's built-in hub via a pairing string. HUB is the control directory
//   of the live hub on the host (see src-tauri/src/hub/live.rs);
// - selfupdate: the release build installs an APK (the APK variable) over itself, served by the live hub. On the way:
//   Android 17's local network permission, the "Install unknown apps" switch, the notification that leads back;
// - release: the release build with R8 optimization. A new profile, then QR scanning: camera refused, rotation, "Back",
//   and a real code read by the emulator's camera.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, renameSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { _android as android } from "playwright-core";

const shots = process.env.SHOTS;
const phase = process.env.PHASE ?? "fresh";
const PASS = "test-pass-9431";
const MSG = "Перевірка з телефона: замовити борошно";

let failed = 0;
const check = (ok, what) => {
  console.log(`  ${ok ? "✓" : "✗"} ${what}`);
  if (!ok) failed++;
};

// With several devices in adb, ANDROID_SERIAL picks one, the same as for adb itself.
const devices = async () =>
  (await android.devices()).filter((d) => !process.env.ANDROID_SERIAL || d.serial() === process.env.ANDROID_SERIAL);
let [device] = await devices();
if (!device) throw new Error("Emulator not visible in adb");
// adb sometimes drops its connection to the emulator when the host is under load ("connection terminated: read failed"
// in the adb log), and the WebView connection with it, while the app keeps running. Playwright then keeps a cached,
// already closed page for the device, and sometimes closes the device itself, so every retry fails with "Target page …
// has been closed" or "Device is closed". That's why the device is acquired again.
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function freshDevice() {
  await device.close().catch(() => {});
  for (const end = Date.now() + 90_000; ; await sleep(2_000)) {
    [device] = await devices().catch(() => []);
    if (device) return;
    if (Date.now() > end) throw new Error("Emulator did not come back in adb within 90 s");
  }
}
// Right after launch the WebView can be visible in adb before its page is ready, and connecting then hangs. Hence
// several attempts, each with a time limit.
const within = (p, ms) =>
  Promise.race([p, new Promise((_, no) => setTimeout(() => no(new Error(`took longer than ${ms} ms`)), ms))]);
async function connect() {
  for (let i = 1; ; i++) {
    try {
      const webview = await device.webView({ pkg: "org.workflowice.Workflowice" }, { timeout: 30_000 });
      const p = await within(webview.page(), 20_000);
      await within(p.locator("#root > *").first().waitFor({ timeout: 20_000 }), 25_000);
      return p;
    } catch (e) {
      if (i === 4) throw e;
      console.error(`  … WebView not ready yet (${e.message}), attempt ${i + 1}`);
      await freshDevice();
      // Only an app restart releases a hung DevTools connection. The data is kept.
      if (i >= 3) {
        await device.shell("am force-stop org.workflowice.Workflowice");
        await device.shell("am start -W -n org.workflowice.Workflowice/.MainActivity");
      }
      await sleep(3_000);
    }
  }
}
// The connection dropped mid-check: connect to the same page again, with its screen and data unchanged.
async function relink() {
  await freshDevice();
  page = await connect();
  page.setDefaultTimeout(20_000);
  nav = page.getByRole("navigation", { name: "Workflowice" });
  await page.waitForTimeout(800);
}

/** Open a section: from the bar, or from "More" next to it, where Stats and Settings are since 0.65. */
async function section(name) {
  const inBar = nav.getByRole("button", { name, exact: true });
  if (await inBar.count()) return inBar.click();
  await nav.getByRole("button", { name: "Ще", exact: true }).click();
  await page.getByRole("dialog").getByRole("button", { name }).click();
}

/** Whether the spare way has put the update where the user looks for it. */
const savedUpdate = async () => /Workflowice-update\.apk/.test(await sh("ls /sdcard/Download"));

/** The selfupdate phase; `hub` and `invoke` are from the hub phase. */
async function selfUpdate(hub, invoke) {
  const DRAFT = "Недописане перед оновленням";
  const installedAt = async () =>
    (await sh("dumpsys package org.workflowice.Workflowice")).match(/lastUpdateTime=(.*)/)?.[1];
  const back = async () => {
    await freshDevice();
    page = await connect();
    page.setDefaultTimeout(20_000);
    nav = page.getByRole("navigation", { name: "Workflowice" });
    await signIn();
    await nav.waitFor();
  };
  await page.getByRole("textbox", { name: "Що ви робите?" }).first().fill(DRAFT);
  await closeKeyboard();
  await section("Налаштування");
  await page.getByRole("button", { name: "Синхронізація" }).click();
  await page.getByLabel("Рядок підключення").fill((await hub("pair")).text);
  const connectBtn = page.getByRole("button", { name: "Підключити", exact: true });
  await connectBtn.click();
  if (sdk >= 37) {
    // First a refusal: nothing breaks, and the page says what doesn't work.
    await page.getByRole("button", { name: "Далі" }).click();
    check(await tapNative(/permission_deny_button/), "Android asks for the local network, refused");
    check(await appears(page.getByTestId("local-network-off")), "after the refusal the page says what does not work");
    check(!(await invoke("sync_status")).connected, "and nothing is connected");
    await page.getByRole("button", { name: "Дозволити доступ" }).click();
    check(await tapNative(/permission_allow_button/), "the button asks again, allowed");
    check(
      await page
        .getByTestId("local-network-off")
        .waitFor({ state: "detached" })
        .then(
          () => true,
          () => false,
        ),
      "the notice is gone",
    );
    await connectBtn.click();
  } else await allowLocalNetwork();
  check(
    await until(async () => (await invoke("sync_status")).state === "ok", 60_000),
    "connected to the PC in the local network",
  );
  const served = await hub(`apkfile ${process.env.APK}`);
  if (!served.ok) throw new Error(`the hub does not serve the APK: ${served.text}`);

  await page.getByRole("button", { name: "Назад" }).first().click();
  await page.getByRole("button", { name: "Про програму" }).click();
  const button = page.getByRole("button", { name: "Завантажити й оновити" });
  await button.waitFor({ timeout: 60_000 });
  const before = await installedAt();
  const pid = await pidOf();
  // The spare way, without the permission to install: the file goes to Downloads and that folder opens.
  await button.click();
  await sh("rm -f /sdcard/Download/Workflowice-update*.apk"); // of an earlier run
  await page.getByRole("button", { name: "Зберегти файл у «Завантаження»" }).click();
  const inDownloads = async () => /documentsui|downloads/i.test(await topWindow());
  check(await until(inDownloads, 90_000), "APK downloaded from the PC and verified — the Downloads folder opened");
  check(await savedUpdate(), "the update is in Downloads under its usual name");
  for (let i = 0; i < 3 && (await inDownloads()); i++) {
    await sh("input keyevent 4");
    await sleep(1_500);
  }
  check(await appears(page.getByText(/Workflowice-update\.apk — у/)), "back in the app: it says where the file is");
  check((await pidOf()) === pid, "app is alive after the Downloads folder");
  await button.click();
  await page.getByRole("button", { name: "Відкрити налаштування Android" }).click();
  check(
    await until(async () => /settings/i.test(await topWindow()), 15_000),
    "Android's screen with the switch opened",
  );
  check(await tapNative(/class="android\.widget\.Switch"|text="Allow from this source"/), "the switch is on");
  await sleep(2_000);
  const killed = (await pidOf()) !== pid;
  console.log(`  · Android ${sdk} ${killed ? "closed the app" : "kept the app"} when the switch was turned on`);
  if (killed) {
    await sh("am start -W -n org.workflowice.Workflowice/.MainActivity");
    await back();
  } else await sh("input keyevent 4");
  // The rest goes by itself: download, the notification question (Android 13+), installing.
  if (sdk >= 33) check(await tapNative(/permission_allow_button/, 90_000), "the notification question");
  let asked = false;
  const replaced = await until(async () => {
    if ((await installedAt()) !== before) return true;
    if (/packageinstaller/i.test(await topWindow())) {
      asked = (await tapNative(/resource-id="android:id\/button1"|resource-id="[^"]*:id\/ok_button"/, 3_000)) || asked;
    }
    return false;
  }, 120_000);
  check(replaced, `the app replaced itself, ${asked ? "after Android's own question" : "without a question"}`);
  if (!replaced) return;
  const noted = async () =>
    (await sh("dumpsys notification --noredact")).includes("String (Workflowice оновлено до 99.0.0)");
  const open = async () => /MainActivity/.test(await topWindow());
  // Android 17 reopens the app that was on screen; older versions leave the way back to the notification.
  // The old window may still be listed for a moment, so look only after a pause.
  await sleep(4_000);
  if (await open()) console.log(`  · Android ${sdk} opened the updated app by itself`);
  else {
    check(await until(noted, 20_000), "a notification says that the app was updated");
    await sh("input keyevent 3");
    await sh("cmd statusbar expand-notifications");
    check(await tapNative(/text="Workflowice оновлено до 99\.0\.0"/), "tapping it");
    check(await until(open, 20_000), "opens the app");
  }
  await back();
  check(await appears(page.getByText(/Є нова версія 99\.0\.0|Перевіряю/).first(), 30_000), "the user is back in About");
  check(!(await noted()), "the notification is gone");
  await page.getByRole("button", { name: "Назад" }).first().click();
  await section("Чат");
  const field = page.getByRole("textbox", { name: "Що ви робите?" }).first();
  check(
    (await field.innerText().catch(() => "")).includes(DRAFT) || (await field.inputValue().catch(() => "")) === DRAFT,
    "the unfinished message is still there",
  );
  check((await invoke("sync_status")).connected, "sync is still connected");
}

let page = await connect();
let nav; // the section bar; bound again if the WebView connection had to be restored
page.setDefaultTimeout(20_000);
// Takes the focus off the field and waits for the keyboard to close: while it is open, the section bar is hidden, and a
// screenshot drops the WebView connection on the emulator.
const closeKeyboard = async () => {
  await page.evaluate(() => document.activeElement?.blur?.()).catch(() => {});
  // The keyboard takes up to several seconds to hide on a slow emulator: wait until the app notices.
  await page
    .waitForFunction(() => !document.documentElement.classList.contains("kb-open"), null, { timeout: 10_000 })
    .catch(() => {});
};
const take = async (name) => {
  await closeKeyboard();
  await page.waitForTimeout(800);
  await page.screenshot({ path: `${shots}/${name}.png` });
};
const shot = async (name) => {
  if (!shots) return;
  for (let attempt = 1; ; attempt++) {
    try {
      await take(name);
      return;
    } catch (e) {
      // The DevTools connection sometimes drops (adb, or a heavy screenshot without a GPU) while the app lives on:
      // connect to the same page again and retry, a few times at most.
      if (attempt === 4 || !/closed/.test(String(e?.message))) throw e;
      console.error("  … WebView connection dropped during screenshot, reconnecting");
      await relink();
    }
  }
};

// The session doesn't survive a restart, so the app asks for the password and accepts the same one.
async function signIn() {
  await page.locator('input[type="password"]').first().fill(PASS);
  await page.getByRole("button", { name: "Увійти" }).click();
}

// Android's own windows, outside the WebView.
const sh = async (cmd) => String(await device.shell(cmd));
const sdk = Number(await sh("getprop ro.build.version.sdk"));
const pidOf = async () => (await sh("pidof org.workflowice.Workflowice")).trim();
const topWindow = async () => (await sh("dumpsys activity activities")).match(/ResumedActivity.*/)?.[0] ?? "";
const until = async (f, ms) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(700)) if (await f()) return true;
  return false;
};
/** Taps the first element on screen whose description in the UI dump matches; `false` if there is none in time. */
const tapNative = (re, ms = 15_000) =>
  until(async () => {
    const dump = await sh("uiautomator dump /sdcard/ui.xml >/dev/null 2>&1; cat /sdcard/ui.xml");
    const b = (dump.match(/<node [^>]*>/g) ?? [])
      .find((n) => re.test(n))
      ?.match(/bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/)
      ?.slice(1)
      .map(Number);
    if (!b) return false;
    await sh(`input tap ${(b[0] + b[2]) >> 1} ${(b[1] + b[3]) >> 1}`);
    return true;
  }, ms);
const appears = (locator, ms = 20_000) =>
  locator.waitFor({ timeout: ms }).then(
    () => true,
    () => false,
  );
/** Android 17+: the explanation and Android's question before contacting the PC; older versions ask nothing. */
async function allowLocalNetwork() {
  const next = page.getByRole("button", { name: "Далі" });
  if (sdk < 37) {
    check(!(await appears(next, 2_000)), "this Android has no local network permission, and nothing is asked");
    return;
  }
  check(await appears(next), "before contacting the PC the app explains the local network permission");
  await next.click();
  check(await tapNative(/permission_allow_button/), "Android asks for the permission");
}

if (phase !== "update" && phase !== "hub") {
  // On first launch the app uses the system language, and the emulator is in English. Older versions installed by the
  // fresh phase don't do that, so it's checked on the release build; then the user picks Ukrainian on the first screen.
  const lang = await page.evaluate(() => document.documentElement.lang);
  if (phase === "release") check(lang === "en", `first launch uses the system language (en-US → "${lang}")`);
  if (lang !== "uk" && (await page.locator("select.lang-select").count())) {
    if (shots) {
      // The same screen for the guides in other languages (docs/img), the Ukrainian one goes to docs/img/uk.
      await page.locator("select.lang-select").selectOption("en");
      await page.waitForFunction(() => document.documentElement.lang === "en");
      await page.getByLabel("Your name").fill("Test Phone");
      await page.getByLabel("Login").fill("phone");
      await page.locator('input[type="password"]').nth(0).fill(PASS);
      await page.locator('input[type="password"]').nth(1).fill(PASS);
      await shot("android-welcome");
    }
    await page.locator("select.lang-select").selectOption("uk");
    await page.waitForFunction(() => document.documentElement.lang === "uk");
  }
  await page.getByLabel("Ваше ім'я").fill("Тест Телефон");
  await page.getByLabel("Логін").fill("phone");
  await page.locator('input[type="password"]').nth(0).fill(PASS);
  await page.locator('input[type="password"]').nth(1).fill(PASS);
  await shot("uk/android-welcome");
  await page.getByRole("button", { name: "Створити профіль" }).click();
  await page.getByText("Ваш ключ відновлення").waitFor();
  await page.getByText("Я зберіг(ла) ключ у надійному місці").click();
  await page.getByRole("button", { name: "Почати роботу" }).click();
} else {
  await signIn();
}

nav = page.getByRole("navigation", { name: "Workflowice" });
await nav.waitFor();

if (phase === "hub" || phase === "selfupdate") {
  // The live hub on the host is the real core with TLS. The emulator connects to 10.0.2.2, and the hub sees connections
  // from 127.0.0.1.
  const dir = process.env.HUB;
  if (!dir) throw new Error("HUB — hub control directory");
  let seq = 0;
  const hub = async (cmd, ms = 60_000) => {
    const n = String(++seq);
    writeFileSync(`${dir}/cmd.tmp`, `${n} ${cmd}`);
    renameSync(`${dir}/cmd.tmp`, `${dir}/cmd`);
    for (const end = Date.now() + ms; Date.now() < end;) {
      let done = "";
      try {
        done = readFileSync(`${dir}/done`, "utf8");
      } catch {
        /* not there yet */
      }
      const [m, res, ...rest] = done.split(" ");
      if (m === n) return { ok: res === "ok", text: rest.join(" ") };
      await new Promise((r) => setTimeout(r, 300));
    }
    throw new Error(`hub did not answer "${cmd.split(" ")[0]}"`);
  };
  const invoke = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  if (phase === "selfupdate") {
    await selfUpdate(hub, invoke);
    await hub("quit").catch(() => {});
    await device.close();
    if (failed) {
      console.error(`✗ Failed checks: ${failed}`);
      process.exit(1);
    }
    console.log("✓ The app updates itself and leads back");
    process.exit(0);
  }
  const today = await page.evaluate(() => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  });
  const onPhone = async (text, ms) => {
    for (const end = Date.now() + ms; Date.now() < end;) {
      if ((await invoke("messages_day", { day: today })).some((m) => String(m.body).includes(text))) return true;
      await new Promise((r) => setTimeout(r, 1_000));
    }
    return false;
  };
  const status = page
    .getByRole("status")
    .filter({ hasText: /ПК|Синхроніз|Запускаю/ })
    .first();
  const waitState = async (re, ms) => {
    for (const end = Date.now() + ms; Date.now() < end;) {
      if (re.test((await status.textContent().catch(() => "")) ?? "")) return true;
      await new Promise((r) => setTimeout(r, 1_000));
    }
    return false;
  };
  const PC1 = "Запис із ПК до підключення (вигадані дані)";
  const PC2 = "Запис із ПК після перезапуску вузла (вигадані дані)";
  const PH = "Запис із телефона для ПК (вигадані дані)";
  check((await hub(`pcmsg ${today} ${PC1}`)).ok, "PC has an entry, hub is running");

  await section("Налаштування");
  await page.getByRole("button", { name: "Синхронізація" }).click();
  const link = page.getByLabel("Рядок підключення");
  const connectBtn = page.getByRole("button", { name: "Підключити", exact: true });

  // A string with another root for the same name, as from a spoofed PC: pinning must reject it.
  await link.fill((await hub("pairbad")).text);
  await connectBtn.click();
  await allowLocalNetwork();
  await page
    .waitForFunction(
      () => ![...document.querySelectorAll("button")].some((b) => b.textContent?.includes("Підключаю")),
      null,
      { timeout: 60_000 },
    )
    .catch(() => {});
  await page.waitForTimeout(1_000);
  const bad = await invoke("sync_status");
  check(
    !bad.connected,
    "a string with a foreign root does not connect the phone (PC certificate did not match the QR)",
  );

  // The real string, as from "Copy string" on the PC.
  await link.fill((await hub("pair")).text);
  await connectBtn.click();
  check(await waitState(/Синхронізовано/, 90_000), "phone connected to the PC via pairing string and synced");
  const st = await invoke("sync_status");
  check(st.connected && st.source === "pc", `sync source on the phone is the PC (${st.source})`);
  check((await page.getByText(/ПК, що роздає синхронізацію/).count()) > 0, "status says sync comes from the PC");
  check(
    st.addresses.some((a) => a.startsWith("10.0.2.2:")),
    "phone connects to the PC address from the QR",
  );
  check(await onPhone(PC1, 60_000), "entry from the PC appeared on the phone");

  await section("Чат");
  await page.getByRole("textbox", { name: "Що ви робите?" }).first().fill(PH);
  await page.getByRole("button", { name: "Надіслати" }).click();
  await page.getByText(PH).first().waitFor();
  // The cursor stays in the field after sending: dismiss the keyboard so that the section bar comes back.
  await page.evaluate(() => document.activeElement?.blur?.());
  const kbGone = () =>
    page
      .waitForFunction(() => !document.documentElement.classList.contains("kb-open"), null, { timeout: 10_000 })
      .then(
        () => true,
        () => false,
      );
  if (!(await kbGone())) {
    await device.shell("input keyevent 4");
    await kbGone();
  }
  await invoke("sync_now");
  check((await hub(`has ${PH}`, 90_000)).ok, "entry from the phone reached the PC profile");

  // Update from the PC: it serves an APK of a newer version, and the phone shows it in "About". Without the permission
  // to install, the app offers to save the file instead. The APK is a fake without a signature, so the app must refuse it
  // both ways. A real file, saved and installed: selfupdate.
  check((await hub("apk 99.0.0 99000000")).ok, "PC serves APK version 99.0.0");
  await section("Налаштування");
  await page.getByRole("button", { name: "Про програму" }).click();
  check(
    await page
      .getByText(/Є нова версія 99\.0\.0/)
      .waitFor({ timeout: 60_000 })
      .then(
        () => true,
        () => false,
      ),
    "phone sees the update from the PC",
  );
  await page.getByRole("button", { name: "Завантажити й оновити" }).click();
  check(
    await appears(page.getByText(/Дозволити з цього джерела/)),
    "without the permission to install, the app explains it first",
  );
  await sh("rm -f /sdcard/Download/Workflowice-update*.apk"); // of an earlier run
  await page.getByRole("button", { name: "Зберегти файл у «Завантаження»" }).click();
  const foreign = page.getByText(/файл не від цієї програми/);
  check(await appears(foreign, 90_000), "an APK with a foreign signature is not even saved for the user");
  check(!(await savedUpdate()), "nothing in Downloads");
  await device.shell("appops set org.workflowice.Workflowice REQUEST_INSTALL_PACKAGES allow");
  if (!(await pidOf())) throw new Error("the app was closed by appops");
  await page.getByRole("button", { name: "Завантажити й оновити" }).click();
  check(await until(async () => !(await foreign.isVisible()), 10_000), "a new attempt begins");
  await tapNative(/permission_allow_button/, 8_000); // notifications, Android 13+
  check(await appears(foreign, 90_000), "an APK with a foreign signature is refused, not installed");
  // On a phone an open settings section replaces the list: go back to the list.
  await page.getByRole("button", { name: "Назад" }).first().click();

  // The PC is gone (app closed, profile locked): the phone must say exactly "PC unavailable".
  await section("Налаштування");
  await page.getByRole("button", { name: "Синхронізація" }).click();
  check((await hub("stop")).ok, "hub on the PC stopped");
  await page.getByRole("button", { name: "Синхронізувати зараз" }).click();
  check(await waitState(/ПК недоступний/, 90_000), 'phone shows "PC unavailable"');
  check(
    (await page.getByText(/програму на ПК закрито/).count()) > 0,
    "next to it — an explanation why the PC may be unavailable",
  );
  await shot("android-sync-pc-offline");

  // The PC is back on the same port: the connection recovers by itself, without a new QR.
  const again = await hub("start");
  check(again.ok, `hub runs again on the same port (${again.text})`);
  check((await hub(`pcmsg ${today} ${PC2}`)).ok, "new entry on the PC after restart");
  await page.getByRole("button", { name: "Синхронізувати зараз" }).click();
  check(await waitState(/Синхронізовано/, 120_000), "phone reconnected to the PC without a new QR");
  check(await onPhone(PC2, 60_000), "entry made on the PC after restart reached the phone");
  check((await invoke("sync_status")).source === "pc", "after recovery the source is the same PC");

  await hub("quit").catch(() => {});
  await device.close();
  if (failed) {
    console.error(`✗ Failed checks: ${failed}`);
    process.exit(1);
  }
  console.log('✓ Phone ↔ PC: two-way sync, "PC unavailable" and recovery');
  process.exit(0);
}

if (phase === "release") {
  await section("Налаштування");
  await page.getByRole("button", { name: "Синхронізація" }).click();
  const field = page.getByPlaceholder("wfsync1:…");
  const invoke = (cmd) => page.evaluate((c) => window.__TAURI_INTERNALS__.invoke(c), cmd);
  const scan = () => page.getByRole("button", { name: "Сканувати QR з ПК" }).click();
  const top = async () =>
    String(await device.shell("dumpsys activity activities"))
      .split("\n")
      .find((l) => /topResumedActivity/.test(l)) ?? "";
  const onTop = async (name, ms = 15_000) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(500)) if (name.test(await top())) return true;
    return false;
  };

  // Permission refused: the user learns why, and the string can still be typed in.
  await scan();
  check(await onTop(/permissioncontroller/), "scanning asks for the camera permission");
  const dump = String(await device.shell("uiautomator dump /dev/tty"));
  const deny = dump
    .match(/resource-id="[^"]*permission_deny_button"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/)
    ?.slice(1)
    .map(Number);
  if (!deny) throw new Error("the deny button was not found in the permission dialog");
  await device.shell(`input tap ${(deny[0] + deny[2]) / 2} ${(deny[1] + deny[3]) / 2}`);
  check(await onTop(/MainActivity/), "after a refusal the app returns to the sync screen");
  check(
    await page
      .getByText(/Без доступу до камери/)
      .waitFor({ timeout: 10_000 })
      .then(
        () => true,
        () => false,
      ),
    "the camera refusal is explained",
  );
  check(await field.isEditable(), "the connection string can be pasted by hand");

  // Permission granted: the release build (R8) reads camera frames, survives rotation and "Back".
  await device.shell("pm grant org.workflowice.Workflowice android.permission.CAMERA");
  await scan();
  check(await onTop(/ScanActivity/), "with the permission the camera opens at once");
  await device.shell("settings put system accelerometer_rotation 0");
  await device.shell("settings put system user_rotation 1");
  await sleep(4_000);
  check(await onTop(/ScanActivity/), "rotating the phone does not close the scanner");
  await device.shell("settings put system user_rotation 0");
  await sleep(4_000);
  await device.shell("input keyevent 4");
  check(await onTop(/MainActivity/), '"Back" closes the scanner');
  check((await field.inputValue()) === "", "a closed scanner fills in nothing");

  // A real scan: the emulator's camera walks through a virtual room to a poster with a QR code as dense as a pairing
  // one. The poster repeats this text; it is not a valid pairing string, so the app must show it but not connect.
  // The code sits in the upper part of the picture because a chair in the room hides the lower part.
  const SCANNED = `wfsync1p:${"a7Kq".repeat(175)}`;
  const emu = (...args) => execFileSync("adb", ["-s", device.serial(), "emu", ...args], { stdio: "ignore" });
  emu("virtualscene-image", "wall", fileURLToPath(new URL("android-scan-poster.png", import.meta.url)));
  await scan();
  await onTop(/ScanActivity/);
  emu("automation", "play", `${process.env.ANDROID_HOME}/emulator/resources/macros/Walk_to_image_room`);
  check(await onTop(/MainActivity/, 60_000), "the camera reads the QR code and the scanner closes by itself");
  check((await field.inputValue()) === SCANNED, "the QR text reaches the field unchanged");
  check((await invoke("sync_status")).connected === false, "a fake pairing string does not connect");
  check(
    String(await device.shell("pidof org.workflowice.Workflowice")).trim() !== "",
    "QR scanning does not crash the app",
  );
  // More "Back" presses (from a settings section, from settings to the chat, and minimizing on the main page) don't
  // crash the app.
  for (let i = 0; i < 3; i++) {
    await device.shell("input keyevent 4");
    await new Promise((r) => setTimeout(r, 1_000));
  }
  await new Promise((r) => setTimeout(r, 3_000));
  check(
    String(await device.shell("pidof org.workflowice.Workflowice")).trim() !== "",
    '"Back" minimizes the app instead of crashing it',
  );
  // Battery: a minimized app uses almost no CPU and does not keep the phone awake.
  await device.shell("input keyevent 3");
  await new Promise((r) => setTimeout(r, 5_000));
  const cpu = async () => {
    const now = String(await device.shell("pidof org.workflowice.Workflowice")).trim();
    const raw = String(await device.shell(`cat /proc/${now}/stat`));
    // After the process name in "(…)" the fields are space-separated; utime and stime are the 14th and 15th.
    const f = raw
      .slice(raw.lastIndexOf(")") + 2)
      .trim()
      .split(/\s+/);
    const t = Number(f[11]) + Number(f[12]);
    if (!Number.isFinite(t)) throw new Error(`cannot read /proc/${now}/stat: ${raw.slice(0, 80)}`);
    return t;
  };
  const before = await cpu();
  await new Promise((r) => setTimeout(r, 60_000));
  const used = (await cpu()) - before;
  check(used < 120, `minimized app uses ${used * 10} ms of CPU per minute (limit 1.2 s)`);
  const locks = String(await device.shell("dumpsys power"))
    .split("\n")
    .filter((l) => /WAKE_LOCK/.test(l) && /workflowice/i.test(l));
  check(locks.length === 0, "minimized app does not keep the phone awake");
  await device.close();
  if (failed) {
    console.error(`✗ Failed checks: ${failed}`);
    process.exit(1);
  }
  console.log("✓ Release build works on the emulator");
  process.exit(0);
}
const box = await nav.boundingBox();
const vh = page.viewportSize()?.height ?? (await page.evaluate(() => innerHeight));
check(box && box.y > vh * 0.8, "sections are at the bottom of the screen");
// The fresh phase may run a previous version, which had no Flow on the phone.
if (phase !== "fresh") {
  await section("Flow");
  await page.getByRole("button", { name: "Додати комп'ютер" }).waitFor();
  // Whatever a text of another computer managed to do, the window never leaves the app (src-tauri/src/stay.rs).
  await page.evaluate(() => {
    window.wfSamePage = true;
    location.assign("https://example.invalid/");
  });
  await new Promise((r) => setTimeout(r, 1500));
  const stayed = await page.evaluate(() => window.wfSamePage === true && location.hostname === "tauri.localhost");
  check(stayed, "the window does not go to another site");
  // Playwright waits for the refused navigation for ever: take a new connection to the same page.
  await relink();
  check(true, "Flow offers to add a computer");
  await section("Чат");
}

if (phase === "fresh") {
  await page.getByRole("textbox", { name: "Що ви робите?" }).first().fill(MSG);
  await page.getByRole("button", { name: "Надіслати" }).click();
}
await page.getByText(MSG).first().waitFor();
check(true, phase === "fresh" ? "chat entry created" : "chat entry survived the update");
await closeKeyboard();

// Keyboard: after a real tap on the field the section bar hides and the input stays visible above the keyboard; with
// the keyboard closed the bar is back. Only in the update phase, because the fresh phase may run the previous version.
if (phase === "update") {
  const dump = String(await device.shell("uiautomator dump /dev/tty"));
  const m = dump.match(/class="android\.webkit\.WebView"[^>]*bounds="\[(\d+),(\d+)\]/);
  const box = await page.getByRole("textbox", { name: "Що ви робите?" }).first().boundingBox();
  const dpr = await page.evaluate(() => devicePixelRatio);
  if (!m || !box) throw new Error("input field not found on screen");
  await device.shell(
    `input tap ${Math.round(+m[1] + (box.x + box.width / 2) * dpr)} ${Math.round(+m[2] + (box.y + box.height / 2) * dpr)}`,
  );
  await page
    .waitForFunction(() => document.documentElement.classList.contains("kb-open"), null, { timeout: 10_000 })
    .catch(() => {});
  check(
    await page.evaluate(() => document.documentElement.classList.contains("kb-open")),
    "tapping the field opens the keyboard",
  );
  check(!(await nav.isVisible()), "section bar is hidden while the keyboard is open");
  const field = await page.getByRole("textbox", { name: "Що ви робите?" }).first().boundingBox();
  const vh2 = await page.evaluate(() => innerHeight);
  check(field && field.y + field.height <= vh2, "input field is visible above the keyboard");
  await device.shell("input keyevent 4"); // close the keyboard
  await page
    .waitForFunction(() => !document.documentElement.classList.contains("kb-open"), null, { timeout: 10_000 })
    .catch(() => {});
  check(await nav.isVisible(), "keyboard closed — section bar visible again");
}

// Readability on a narrow screen: a long entry with a quote, deeply nested process steps and the report's expand
// arrows. Only in the update phase, which runs the current version.
if (phase === "update") {
  const invoke = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  const today = await page.evaluate(() => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  });
  const LONG =
    "> **Який пиріг печемо на свято?**\n> → Гарбузовий. Але врахуй, що родзинок лишилось небагато, тож половину пирогів краще спекти з маком, а горіхи лишити для торта (вигадані дані для перевірки)";
  await page.getByRole("textbox", { name: "Що ви робите?" }).first().fill(LONG);
  await page.getByRole("button", { name: "Надіслати" }).click();
  await page.getByText("Який пиріг печемо на свято?").first().waitFor();
  const card = await page.locator(".msg-card").last().boundingBox();
  const list = await page
    .locator(".msg-card")
    .last()
    .evaluate((e) => e.closest(".page")?.getBoundingClientRect().width ?? innerWidth);
  check(
    card && card.width >= list * 0.85,
    `a long entry takes almost the full chat width (${Math.round(card?.width ?? 0)} of ${Math.round(list)} px)`,
  );

  // With process steps nested 5 levels deep, the step text must not shrink into a column a few letters wide.
  const msgs = await invoke("messages_day", { day: today });
  const host = msgs.find((m) => String(m.body).includes(MSG));
  let parent = null;
  for (let level = 1; level <= 5; level++) {
    const steps = await invoke("process_step", {
      action: "add",
      refType: "message",
      refId: host.id,
      parentId: parent,
      title: `Рівень ${level}: перевірити запас борошна`,
      body: "- Житнє й пшеничне\n  - вкладений пункт про родзинки",
    });
    parent = steps[steps.length - 1].id;
  }
  // The cursor stays in the field after sending: dismiss the keyboard so that the section bar comes back.
  await page.evaluate(() => document.activeElement?.blur?.());
  await page
    .waitForFunction(() => !document.documentElement.classList.contains("kb-open"), null, { timeout: 10_000 })
    .catch(() => {});
  await section("Процеси");
  await page.getByText(MSG).first().click();
  await page.locator("ol > li.content-card").nth(4).waitFor({ state: "attached" });
  const narrowest = await page
    .locator("ol > li.content-card .msg-md")
    .evaluateAll((els) => (els.length ? Math.min(...els.map((e) => e.getBoundingClientRect().width)) : -1));
  const vw = await page.evaluate(() => innerWidth);
  check(narrowest >= vw * 0.5, `text of the deepest process step is readable (${Math.round(narrowest)} of ${vw} px)`);
  await page
    .getByRole("button", { name: "Назад" })
    .first()
    .click()
    .catch(() => {});

  // "Reduce motion" at the bottom of the "Appearance" tab: tapping the toggle must not scroll the whole document, which
  // would leave only the background visible. Checked with a large system font, where the tab is taller.
  await section("Налаштування");
  await page.getByRole("button", { name: "Вигляд" }).click();
  const motion = page.getByText("Зменшити анімацію").first();
  await motion.scrollIntoViewIfNeeded();
  await motion.tap().catch(() => motion.click());
  await page.waitForTimeout(800);
  const shifted = await page.evaluate(() => Math.round(scrollY));
  const seen = await page.evaluate(
    () =>
      [...document.querySelectorAll(".settings-body *")].filter((e) => {
        const r = e.getBoundingClientRect();
        return r.height > 0 && r.bottom > 0 && r.top < innerHeight;
      }).length,
  );
  check(
    shifted === 0 && seen > 5,
    `"Reduce motion" toggle does not shift the screen (shift ${shifted} px, visible elements ${seen})`,
  );
  await motion.tap().catch(() => motion.click());
  check(
    (await page.getByText("Курсор у терміналі").count()) === 0,
    "terminal cursor setting is not shown on the phone",
  );
  await page
    .getByRole("button", { name: "Назад" })
    .first()
    .click()
    .catch(() => {});

  // Report: the expand arrows are finger-sized (40 px or more) and toggle on tap.
  await section("Звіт");
  const tog = page.locator(".rep-toggle").first();
  await tog.waitFor();
  const tb = await tog.boundingBox();
  check(
    tb && tb.width >= 40 && tb.height >= 40,
    `report expand arrow is finger-sized (${Math.round(tb?.width ?? 0)}×${Math.round(tb?.height ?? 0)} px)`,
  );
  const before = await tog.getAttribute("aria-expanded");
  await tog.tap().catch(() => tog.click());
  await page
    .waitForFunction((b) => document.querySelector(".rep-toggle")?.getAttribute("aria-expanded") !== b, before, {
      timeout: 10_000,
    })
    .catch(() => {});
  check(
    (await page.locator(".rep-toggle").first().getAttribute("aria-expanded")) !== before,
    "tapping the arrow expands and collapses the report item",
  );
  await section("Чат");
}

for (const label of ["Процеси", "Планер", "Нотатки", "Налаштування"]) {
  await section(label);
  await page.waitForTimeout(600);
  const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
  check(!wide, `"${label}": no horizontal scrolling`);
}
await page.getByRole("button", { name: "Синхронізація" }).click();
check((await page.getByText("Підключити").count()) > 0, "settings contain the sync connection");
if (phase === "fresh") {
  // A check of this script itself: drop the adb connection on purpose before a screenshot. The script must reconnect to
  // the same page and continue, and the app must stay alive without a restart.
  const pid = String(await device.shell("pidof org.workflowice.Workflowice")).trim();
  execFileSync("adb", ["-s", device.serial(), "reconnect"], { stdio: "ignore" });
  await sleep(2_000);
  check(
    !(await page.evaluate(() => true).catch(() => false)),
    "an adb drop breaks the WebView connection (as in the failure)",
  );
  if (shots) await shot("uk/android-settings-sync");
  else await relink();
  check((await page.getByText("Підключити").count()) > 0, "after the adb drop the check reconnected to the same page");
  check(
    String(await device.shell("pidof org.workflowice.Workflowice")).trim() === pid,
    "an adb drop does not restart the app",
  );
  if (shots) {
    // The same screen in English, then back to Ukrainian for the checks that follow.
    const pick = async (back, section, lang) => {
      await page.getByRole("button", { name: back }).first().click();
      await page.getByRole("button", { name: section, exact: true }).click();
      await page.locator("select.lang-select").selectOption(lang);
      await page.waitForFunction((l) => document.documentElement.lang === l, lang);
    };
    await pick("Назад", "Мова", "en");
    await page.getByRole("button", { name: "Back" }).first().click();
    await page.getByRole("button", { name: "Sync", exact: true }).click();
    await page.getByText("Connect", { exact: true }).first().waitFor();
    await shot("android-settings-sync");
    await pick("Back", "Language", "uk");
  }
}

// Files, the log and the report on Android. File bytes go through postMessage: as base64 (what the UI sends), in
// chunks, and as a bare Uint8Array. The log becomes one file for "Share". The report goes to
// "Downloads/Workflowice/<login>", and saving it again replaces the file. "Share" isn't opened, because the system
// dialog would cover the app for the following checks.
if (phase === "update") {
  const today = await page.evaluate(() => {
    const d = new Date();
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  });
  const put = (body, n) =>
    page.evaluate(
      async ([kind, day, size]) => {
        const H = {
          "x-name": encodeURIComponent("перевірка.bin"),
          "x-mime": "application/octet-stream",
          "x-kind": "file",
          "x-day": day,
        };
        const inv = (c, a, h) => window.__TAURI_INTERNALS__.invoke(c, a, h ? { headers: h } : undefined);
        const b64 = (bytes) =>
          new Promise((ok) => {
            const r = new FileReader();
            r.onload = () => ok(String(r.result).split(",")[1]);
            r.readAsDataURL(new Blob([bytes]));
          });
        const bytes = new Uint8Array(size).map((_, i) => i % 251);
        try {
          let a;
          if (kind === "raw") a = await inv("attachment_put", bytes, H);
          else if (kind === "b64") a = await inv("attachment_put", { b64: await b64(bytes) }, H);
          else {
            const id = `smoke-${Date.now()}`,
              C = 4 * 1024 * 1024;
            for (let off = 0; off < bytes.length; off += C)
              await inv("upload_chunk", { id, offset: off, data: await b64(bytes.subarray(off, off + C)) });
            a = await inv("attachment_put", {}, { ...H, "x-upload": id });
          }
          await inv("attachment_delete", { id: a.id });
          return a.size;
        } catch (e) {
          return String(e?.message ?? e);
        }
      },
      [body, today, n],
    );
  check((await put("b64", 3000)) === 3000, "a small file (base64 in one call) is saved on the phone");
  check((await put("raw", 300)) === 300, 'a bare Uint8Array is accepted too, without "Expected file bytes"');
  const big = 9 * 1024 * 1024 + 17;
  const bigRes = await put("chunks", big);
  check(bigRes === big, `a large file (9 MB) in chunks is saved completely (${bigRes})`);
  const invoke = (cmd, args) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
  const log = await invoke("logs_share").catch((e) => ({ path: "", mime: String(e?.message ?? e) }));
  check(
    /\/cache\/open\/logs\/workflowice\.log$/.test(log.path) && log.mime === "text/plain",
    `log assembled into one file for "Share" (${log.mime})`,
  );
  const saved = [];
  for (let i = 0; i < 2; i++) {
    const p = await invoke("report_export", { day: today, details: true, lang: "uk" });
    saved.push(await page.evaluate((x) => window.WfAndroid?.saveToDownloads?.(x) ?? "", p));
  }
  check(
    /^Download\/Workflowice\/[^/]+\/\d{4}-\d\d-\d\d\.md$/.test(saved[0]) && saved[0] === saved[1],
    `report saved to "Downloads" (${saved[0]})`,
  );
  const listed = String(await device.shell("ls -R /sdcard/Download/Workflowice"))
    .split(/\s+/)
    .filter((f) => f.startsWith(today));
  check(
    listed.filter((f) => f.endsWith(".md")).length === 1,
    `report file is visible in "Downloads", saving again does not create a copy (${listed.join(", ")})`,
  );
}

// The system "Back" closes what is open, leaves a nested view or returns to the previous page, and minimizes the app
// only on the main page (chat).
if (phase === "update") {
  const back = async () => {
    await device.shell("input keyevent 4");
    await page.waitForTimeout(1_000);
  };
  const shown = () =>
    page
      .locator(".shell")
      .getAttribute("data-page")
      .catch(() => null);
  const resumed = async () =>
    String(await device.shell("dumpsys activity activities"))
      .split("\n")
      .filter((l) => /ResumedActivity/.test(l))
      .join(" ");
  // The first "Back" with the keyboard open only hides the keyboard, so start without it.
  await page.evaluate(() => document.activeElement?.blur?.());
  await page
    .waitForFunction(() => !document.documentElement.classList.contains("kb-open"), null, { timeout: 10_000 })
    .catch(() => {});
  // The "Sync" section, a nested settings view, is open now: "Back" leads to the section list.
  await back();
  check(
    (await shown()) === "settings" && (await page.getByRole("button", { name: "Синхронізація" }).isVisible()),
    '"Back" from a settings section goes to the section list',
  );
  await back();
  check((await shown()) === "notes", `"Back" from settings goes to the previous page, "Notes" (${await shown()})`);
  check(/org\.workflowice\.Workflowice/.test(await resumed()), 'after "Back" on pages the app stays open');
  await page.getByRole("button", { name: "Довідка" }).first().click();
  await page.locator(".help-panel").waitFor();
  await back();
  check(
    (await page.locator(".help-panel").count()) === 0 && (await shown()) === "notes",
    '"Back" closes help and keeps the page',
  );
  await section("Чат");
  await page.waitForTimeout(600);
  await back();
  check(!/org\.workflowice\.Workflowice/.test(await resumed()), '"Back" on the main page (chat) minimizes the app');
  check(
    String(await device.shell("pidof org.workflowice.Workflowice")).trim() !== "",
    'app minimized by "Back" is alive',
  );
}

await device.close();
if (failed) {
  console.error(`✗ Failed checks: ${failed}`);
  process.exit(1);
}
console.log("✓ App works on the emulator");
process.exit(0);
