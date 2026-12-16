// Profile creation: first launch and "Add profile".
import { LOGIN_RE, MIN_PASSWORD, pwProblem } from "../lib/password";
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "../api";
import { AppLogo } from "../components/AppLogo";
import { LangSelect } from "../components/LangSelect";
import { AvatarCropper } from "../components/AvatarCropper";
import { Field } from "../components/ui";
import { useLang, useT } from "../i18n";
import { today } from "../lib/dates";
import { useApp } from "../state/app";
import { RecoveryKey } from "./RecoveryKey";

export function suggestLogin(name: string): string {
  const map: Record<string, string> = {
    а: "a",
    б: "b",
    в: "v",
    г: "h",
    ґ: "g",
    д: "d",
    е: "e",
    є: "ie",
    ж: "zh",
    з: "z",
    и: "y",
    і: "i",
    ї: "i",
    й: "i",
    к: "k",
    л: "l",
    м: "m",
    н: "n",
    о: "o",
    п: "p",
    р: "r",
    с: "s",
    т: "t",
    у: "u",
    ф: "f",
    х: "kh",
    ц: "ts",
    ч: "ch",
    ш: "sh",
    щ: "shch",
    ю: "iu",
    я: "ia",
    ь: "",
    "'": "",
    "’": "",
  };
  const first = name.trim().toLowerCase().split(/\s+/)[0] ?? "";
  const latin = [...first].map((c) => map[c] ?? c).join("");
  return latin.replace(/[^a-z0-9._-]/g, "").slice(0, 32);
}

export function Onboarding({ onCancel }: { onCancel?: () => void }) {
  const t = useT();
  const { updateAppSettings, setMe } = useApp();
  const lang = useLang();
  const [name, setName] = useState("");
  const [login, setLogin] = useState("");
  const [loginTouched, setLoginTouched] = useState(false);
  const [pw, setPw] = useState("");
  const [pw2, setPw2] = useState("");
  // A photo goes to the crop dialog first; the profile receives the cropped square.
  const [cropFile, setCropFile] = useState<File | null>(null);
  const [avatar, setAvatar] = useState<{ bytes: Uint8Array; mime: string } | null>(null);
  const preview = useMemo(
    () => (avatar ? URL.createObjectURL(new Blob([avatar.bytes as BlobPart], { type: avatar.mime })) : null),
    [avatar],
  );
  useEffect(
    () => () => {
      if (preview) URL.revokeObjectURL(preview);
    },
    [preview],
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [created, setCreated] = useState<{
    key: string;
    name: string;
    login: string;
    meta: Parameters<typeof setMe>[0];
  } | null>(null);

  const effectiveLogin = loginTouched ? login : suggestLogin(name);

  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    // Native WebKitGTK validation hints are English and often invisible, so we validate and explain ourselves.
    const problem = !name.trim()
      ? "onb.nameRequired"
      : !LOGIN_RE.test(effectiveLogin)
        ? "onb.loginBad"
        : pwProblem(pw, pw2);
    if (problem) return setError(t(problem));
    setBusy(true);
    try {
      const r = await api.createProfile(effectiveLogin, name, pw);
      await api.setSetting("lang", lang);
      if (avatar) {
        const a = await api.putFile(avatar.bytes, { name: "avatar", mime: avatar.mime, kind: "avatar", day: today() });
        await api.setSetting("avatarId", a.id);
      }
      setCreated({ key: r.recoveryKey, name: r.profile.name, login: r.profile.login, meta: r.profile });
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  if (created) {
    return (
      <RecoveryKey
        recoveryKey={created.key}
        name={created.name}
        login={created.login}
        onDone={() => setMe(created.meta)}
      />
    );
  }

  return (
    <div className="auth">
      <form className="auth-card raised" noValidate onSubmit={submit}>
        <div className="row">
          <AppLogo height={40} />
          <h1>{t("onb.welcome")}</h1>
        </div>
        <p className="muted" style={{ margin: 0 }}>
          {t("onb.intro")}
        </p>
        <Field label={t("onb.language")}>
          <LangSelect value={lang} label={t("onb.language")} onChange={(v) => updateAppSettings({ uiLang: v })} />
        </Field>
        <Field label={t("onb.name")}>
          <input
            className="input"
            value={name}
            onChange={(e) => {
              setName(e.target.value);
              setError(null);
            }}
            placeholder={t("onb.namePh")}
            required
            maxLength={60}
            autoFocus
          />
        </Field>
        <Field label={t("onb.login")} hint={t("onb.loginHint")}>
          <input
            className="input"
            value={effectiveLogin}
            required
            pattern="[a-z0-9._\-]{2,32}"
            onChange={(e) => {
              setLoginTouched(true);
              setLogin(e.target.value.toLowerCase());
              setError(null);
            }}
          />
        </Field>
        <Field label={t("onb.password")} hint={t("onb.passwordHint")}>
          <input
            className="input"
            type="password"
            value={pw}
            onChange={(e) => {
              setPw(e.target.value);
              setError(null);
            }}
            required
            minLength={MIN_PASSWORD}
            autoComplete="new-password"
          />
        </Field>
        <Field label={t("onb.password2")}>
          <input
            className="input"
            type="password"
            value={pw2}
            onChange={(e) => {
              setPw2(e.target.value);
              setError(null);
            }}
            required
            minLength={MIN_PASSWORD}
            autoComplete="new-password"
          />
        </Field>
        <Field label={t("onb.avatar")} hint={avatar ? t("avatar.chosen") : t("onb.avatarHint")}>
          <span className="row">
            {preview && (
              <span className="avatar lg" aria-hidden="true">
                <img src={preview} alt="" />
              </span>
            )}
            <input
              className="input grow"
              type="file"
              accept="image/*"
              onChange={(e) => {
                const f = e.target.files?.[0];
                e.target.value = "";
                if (f) setCropFile(f);
              }}
            />
          </span>
        </Field>
        {cropFile && (
          <AvatarCropper
            file={cropFile}
            onCancel={() => setCropFile(null)}
            onSave={(r) => {
              setAvatar(r);
              setCropFile(null);
            }}
          />
        )}
        {error && (
          <p className="error-text" role="alert">
            {error}
          </p>
        )}
        <div className="row" style={{ justifyContent: "flex-end" }}>
          {onCancel && (
            <button type="button" className="btn" onClick={onCancel}>
              {t("common.cancel")}
            </button>
          )}
          <button className="btn primary" disabled={busy}>
            {busy ? t("onb.creating") : t("onb.create")}
          </button>
        </div>
      </form>
    </div>
  );
}
