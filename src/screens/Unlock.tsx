// Profile sign-in: the last used profile is preselected.
import { AppLogo } from "../components/AppLogo";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorCode, errorMessage, type ProfileMeta } from "../api";
import { Avatar, Field } from "../components/ui";
import { useT } from "../i18n";
import { useApp } from "../state/app";
import { Icon } from "../components/Icon";
import {
  declineFingerprint,
  enableFingerprint,
  fingerprintOn,
  FingerprintReset,
  forgetFingerprint,
  passwordByFingerprint,
  shouldOfferFingerprint,
} from "../lib/fingerprint";
import { MIN_PASSWORD, pwProblem } from "../lib/password";

export function Unlock({ onNewProfile, initialId }: { onNewProfile: () => void; initialId?: string | null }) {
  const t = useT();
  const { profiles, setMe } = useApp();
  const [id, setId] = useState<string | null>(initialId ?? profiles.lastProfile ?? profiles.profiles[0]?.id ?? null);
  const [mode, setMode] = useState<"password" | "recover" | "choose">("password");
  const [pw, setPw] = useState("");
  const [key, setKey] = useState("");
  const [newPw, setNewPw] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  // After a password sign-in on a phone with fingerprints, offer fingerprint unlock once.
  const [offer, setOffer] = useState<{ meta: ProfileMeta; pw: string } | null>(null);

  const profile = profiles.profiles.find((p) => p.id === id) ?? profiles.profiles[0] ?? null;
  const fp = !!profile && fingerprintOn(profile.id);

  const run = async (
    f: () => Promise<ProfileMeta>,
    wrongText: string,
    after?: (m: ProfileMeta) => Promise<boolean>,
  ) => {
    setBusy(true);
    setError(null);
    try {
      const m = await f();
      if (!after || !(await after(m))) setMe(m);
    } catch (e) {
      setError(errorCode(e) === "wrong_secret" ? wrongText : errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const byFingerprint = useCallback(async () => {
    if (!profile) return;
    setError(null);
    try {
      const saved = await passwordByFingerprint(profile.id, t("fp.reason"));
      if (saved === null) return;
      setBusy(true);
      try {
        setMe(await api.unlock(profile.id, saved));
      } catch (e) {
        // The password was changed (via key recovery), so the stored one no longer works.
        if (errorCode(e) === "wrong_secret") {
          forgetFingerprint(profile.id);
          setError(t("fp.stale"));
        } else setError(errorMessage(e));
      } finally {
        setBusy(false);
      }
    } catch (e) {
      setError(e instanceof FingerprintReset ? t("fp.reset") : errorMessage(e));
    }
  }, [profile, setMe, t]);

  // Prompt for the fingerprint as soon as the sign-in screen opens (once per profile).
  const asked = useRef<string | null>(null);
  useEffect(() => {
    if (!fp || mode !== "password" || !profile || asked.current === profile.id) return;
    asked.current = profile.id;
    void byFingerprint();
  }, [fp, mode, profile, byFingerprint]);

  if (offer && profile) {
    const done = () => setMe(offer.meta);
    return (
      <div className="auth">
        <div className="auth-card raised stack">
          <div className="row">
            <Icon name="fingerprint" size={28} />
            <h1>{t("fp.offerTitle")}</h1>
          </div>
          <p className="muted" style={{ margin: 0 }}>
            {t("fp.offerText")}
          </p>
          <button
            className="btn primary"
            onClick={() => {
              enableFingerprint(profile.id, offer.pw, t("fp.reasonEnable")).then(done, done);
            }}
          >
            <Icon name="fingerprint" size={16} />
            {t("fp.enable")}
          </button>
          <button
            className="btn ghost"
            onClick={() => {
              declineFingerprint(profile.id);
              done();
            }}
          >
            {t("fp.notNow")}
          </button>
        </div>
      </div>
    );
  }

  if (!profile || mode === "choose") {
    return (
      <div className="auth">
        <div className="auth-card raised">
          <div className="row">
            <AppLogo height={40} />
            <h1>{t("prof.switch")}</h1>
          </div>
          <div className="stack">
            {profiles.profiles.map((p) => (
              <button
                key={p.id}
                className="profile-chip"
                style={{ marginTop: 0 }}
                onClick={() => {
                  setId(p.id);
                  setMode("password");
                  setPw("");
                  setError(null);
                }}
              >
                <Avatar name={p.name} color={p.color} />
                <span className="who">
                  <b>{p.name}</b>
                  <br />
                  <small className="muted">{p.login}</small>
                </span>
              </button>
            ))}
          </div>
          <button className="btn" onClick={onNewProfile}>
            {t("unlock.newProfile")}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="auth">
      <form
        className="auth-card raised"
        noValidate={mode === "recover"}
        onSubmit={(e) => {
          e.preventDefault();
          if (mode === "password") {
            const typed = pw;
            void run(
              () => api.unlock(profile.id, typed),
              t("unlock.wrong"),
              async (meta) => {
                if (!(await shouldOfferFingerprint(profile.id))) return false;
                setOffer({ meta, pw: typed });
                return true;
              },
            );
          } else {
            const problem = pwProblem(newPw, newPw);
            if (problem) {
              setError(t(problem));
              return;
            }
            // New password: the one stored for fingerprint unlock is stale.
            void run(
              () =>
                api.recover(profile.id, key, newPw).then((m) => {
                  forgetFingerprint(profile.id);
                  return m;
                }),
              t("recover.wrong"),
            );
          }
        }}
      >
        <div className="row" style={{ flexDirection: "column", textAlign: "center" }}>
          <Avatar name={profile.name} color={profile.color} size="lg" />
          <h1>{profile.name}</h1>
          <span className="muted">{profile.login}</span>
        </div>
        {mode === "password" ? (
          <Field label={t("common.password")} error={error}>
            <input
              className="input"
              type="password"
              value={pw}
              onChange={(e) => setPw(e.target.value)}
              autoFocus={!fp}
              required
              autoComplete="current-password"
            />
          </Field>
        ) : (
          <>
            <h2>{t("recover.title")}</h2>
            <p className="muted" style={{ margin: 0 }}>
              {t("recover.text")}
            </p>
            <Field label={t("recover.key")}>
              <input
                className="input"
                value={key}
                onChange={(e) => setKey(e.target.value)}
                autoFocus
                required
                placeholder="XXXX-XXXX-…"
              />
            </Field>
            <Field label={t("recover.newPassword")} hint={t("onb.passwordHint")} error={error}>
              <input
                className="input"
                type="password"
                value={newPw}
                onChange={(e) => setNewPw(e.target.value)}
                required
                minLength={MIN_PASSWORD}
                autoComplete="new-password"
              />
            </Field>
          </>
        )}
        <button className="btn primary" disabled={busy}>
          {busy ? t("unlock.opening") : mode === "password" ? t("unlock.enter") : t("recover.do")}
        </button>
        {fp && mode === "password" && (
          <button type="button" className="btn" disabled={busy} onClick={() => void byFingerprint()}>
            <Icon name="fingerprint" size={16} />
            {t("fp.unlock")}
          </button>
        )}
        <div className="row wrap" style={{ justifyContent: "space-between" }}>
          <button
            type="button"
            className="btn ghost sm"
            onClick={() => {
              setMode(mode === "password" ? "recover" : "password");
              setError(null);
            }}
          >
            {mode === "password" ? t("unlock.forgot") : t("common.back")}
          </button>
          <span className="row">
            {profiles.profiles.length > 1 && (
              <button type="button" className="btn ghost sm" onClick={() => setMode("choose")}>
                {t("unlock.other")}
              </button>
            )}
            <button type="button" className="btn ghost sm" onClick={onNewProfile}>
              {t("unlock.newProfile")}
            </button>
          </span>
        </div>
      </form>
    </div>
  );
}
