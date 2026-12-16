// Settings → Profile: fingerprint login on the phone. Not shown on desktop or on a phone without fingerprints.
import { useEffect, useState } from "react";
import { api, errorCode } from "../api";
import { useT } from "../i18n";
import { enableFingerprint, fingerprintAvailable, fingerprintOn, forgetFingerprint } from "../lib/fingerprint";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Field } from "./ui";

export function FingerprintSetting({ profileId }: { profileId: string }) {
  const t = useT();
  const { toast, fail } = useApp();
  const [available, setAvailable] = useState(false);
  const [on, setOn] = useState(() => fingerprintOn(profileId));
  const [pw, setPw] = useState("");
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => {
    fingerprintAvailable()
      .then(setAvailable)
      .catch(() => setAvailable(false));
  }, []);
  if (!available && !on) return null;

  const turnOn = async () => {
    setErr(null);
    try {
      // The password is checked first: encrypting a wrong password under the fingerprint would mean a broken login.
      await api.checkPassword(pw);
      if (await enableFingerprint(profileId, pw, t("fp.reasonEnable"))) {
        setOn(true);
        setPw("");
        toast(t("fp.on"));
      }
    } catch (e) {
      if (errorCode(e) === "wrong_secret") setErr(t("unlock.wrong"));
      else fail(e);
    }
  };

  return (
    <div className="stack" style={{ gap: 10, maxWidth: 420 }}>
      <h3 className="row" style={{ gap: 8 }}>
        <Icon name="fingerprint" size={18} />
        {t("fp.setting")}
      </h3>
      <p className="muted small" style={{ margin: 0 }}>
        {t(on ? "fp.settingOn" : "fp.settingOff")}
      </p>
      {on ? (
        <div>
          <button
            className="btn"
            onClick={() => {
              forgetFingerprint(profileId);
              setOn(false);
            }}
          >
            {t("fp.turnOff")}
          </button>
        </div>
      ) : (
        <form
          className="stack"
          style={{ gap: 10 }}
          onSubmit={(e) => {
            e.preventDefault();
            void turnOn();
          }}
        >
          <Field label={t("common.password")} error={err}>
            <input
              className="input"
              type="password"
              value={pw}
              onChange={(e) => setPw(e.target.value)}
              required
              autoComplete="current-password"
            />
          </Field>
          <div>
            <button className="btn primary">
              <Icon name="fingerprint" size={16} />
              {t("fp.turnOn")}
            </button>
          </div>
        </form>
      )}
    </div>
  );
}
